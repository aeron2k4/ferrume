//! Tiêu chí nghiệm thu issue #4 (class loader 2 tầng + khởi tạo tĩnh).
//!
//! Tự chứa: sinh JAR mẫu trong test (zip) + class file tối thiểu hợp lệ; không
//! cần `javac`, không commit binary JAR.
//!
//! 1. Nạp được class hệ thống (tầng 1) + class ứng dụng từ JAR mẫu (tầng 2).
//! 2. Class ứng dụng trùng tên class hệ thống KHÔNG che được class hệ thống.
//! 3. `<clinit>` mỗi class chạy đúng 1 lần trong một instance, theo thứ tự
//!    phụ thuộc (superclass trước); mỗi instance tách biệt.

use std::io::{Cursor, Write};

use ferrume_jvm::classloader::{
    AppJar, ClassLayer, ClassLoader, JAVA_LANG_OBJECT,
    classgen::{ACC_PUBLIC, ACC_SUPER, MinimalClass, emit_minimal_class},
};

const OP_RETURN: u8 = 0xb1;

fn app_class_bytes(name: &str, super_name: Option<&str>, clinit: bool) -> Vec<u8> {
    emit_minimal_class(&MinimalClass {
        name: name.to_owned(),
        super_name: super_name.map(str::to_owned),
        clinit_code: if clinit { Some(vec![OP_RETURN]) } else { None },
        access_flags: ACC_PUBLIC | ACC_SUPER,
    })
}

/// Sinh JAR mẫu (zip) trong bộ nhớ.
fn make_jar(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut w = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in entries {
            w.start_file(*name, opts).expect("start_file");
            w.write_all(data).expect("write");
        }
        w.finish().expect("finish zip");
    }
    buf
}

// ---------- 1. nạp class hệ thống + class ứng dụng từ JAR mẫu ----------

#[test]
fn loads_system_class_from_bundled_classlib() {
    let mut loader = ClassLoader::with_bundled_system_lib();
    let obj = loader
        .load(JAVA_LANG_OBJECT)
        .expect("load java/lang/Object");
    assert_eq!(obj.name(), JAVA_LANG_OBJECT);
    assert_eq!(obj.layer(), ClassLayer::System);
    // parser class file issue #3 đã chạy.
    assert_eq!(
        obj.class_file().this_class_name().unwrap().as_str(),
        JAVA_LANG_OBJECT
    );
    assert!(obj.class_file().super_class_name().unwrap().is_none());
}

#[test]
fn loads_application_class_from_sample_jar() {
    let hello = app_class_bytes("com/example/Hello", Some(JAVA_LANG_OBJECT), false);
    let jar = make_jar(&[("com/example/Hello.class", &hello)]);
    let app = AppJar::from_bytes("sample.jar", &jar).expect("read jar");
    assert!(app.contains("com/example/Hello"));

    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(app);

    let c = loader.load("com/example/Hello").expect("load app class");
    assert_eq!(c.name(), "com/example/Hello");
    assert_eq!(c.layer(), ClassLayer::Application);
    assert_eq!(c.source(), "sample.jar");
    // superclass java/lang/Object (tầng system) cũng đã nạp.
    assert!(loader.is_loaded(JAVA_LANG_OBJECT));
    assert_eq!(loader.class_count(), 2);
}

// ---------- 2. class app trùng tên class hệ thống KHÔNG che ----------

#[test]
fn application_class_cannot_shadow_system_class() {
    // JAR mẫu chứa java/lang/Object.class giả + có <clinit>. Không được che.
    let fake_object = app_class_bytes(JAVA_LANG_OBJECT, None, true);
    let jar = make_jar(&[
        ("java/lang/Object.class", &fake_object),
        (
            "com/example/Real.class",
            &app_class_bytes("com/example/Real", Some(JAVA_LANG_OBJECT), false),
        ),
    ]);
    let app = AppJar::from_bytes("shadow.jar", &jar).expect("read jar");
    assert!(app.contains(JAVA_LANG_OBJECT)); // app JAR CÓ chứa tên trùng...

    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(app);

    let obj = loader.load(JAVA_LANG_OBJECT).expect("load");
    // ...nhưng tầng system thắng (parent-first).
    assert_eq!(obj.layer(), ClassLayer::System);
    assert!(obj.source().starts_with("classlib:"));
    // <clinit> giả của app Object KHÔNG chạy.
    assert_eq!(loader.clinit_invocations(JAVA_LANG_OBJECT), 0);

    // class app bình thường vẫn nạp; superclass của nó là system Object.
    let real = loader.load("com/example/Real").expect("load real");
    assert_eq!(real.layer(), ClassLayer::Application);
    assert!(loader.is_loaded(JAVA_LANG_OBJECT));
    assert_eq!(loader.clinit_invocations(JAVA_LANG_OBJECT), 0);
}

// ---------- 3. <clinit> đúng 1 lần / instance, theo thứ tự phụ thuộc ----------

#[test]
fn clinit_runs_exactly_once_per_class_per_instance() {
    let c = app_class_bytes("com/example/Once", Some(JAVA_LANG_OBJECT), true);
    let jar = make_jar(&[("com/example/Once.class", &c)]);
    let app = AppJar::from_bytes("once.jar", &jar).unwrap();

    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(app);

    assert_eq!(loader.clinit_invocations("com/example/Once"), 0);
    loader.load("com/example/Once").unwrap();
    assert_eq!(loader.clinit_invocations("com/example/Once"), 1);
    // nạp lại nhiều lần → không chạy lại <clinit>.
    loader.load("com/example/Once").unwrap();
    loader.load("com.example.Once").unwrap(); // '.' tự chuẩn hóa
    assert_eq!(loader.clinit_invocations("com/example/Once"), 1);

    // total nhật ký có đúng 1 bản ghi cho class.
    let recs: Vec<_> = loader
        .clinit_log()
        .iter()
        .filter(|r| r.class == "com/example/Once")
        .collect();
    assert_eq!(recs.len(), 1);
}

#[test]
fn clinit_dependency_order_superclass_first() {
    let base = app_class_bytes("com/example/Base", Some(JAVA_LANG_OBJECT), true);
    let sub = app_class_bytes("com/example/Sub", Some("com/example/Base"), true);
    let jar = make_jar(&[
        ("com/example/Base.class", &base),
        ("com/example/Sub.class", &sub),
    ]);
    let app = AppJar::from_bytes("order.jar", &jar).unwrap();

    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(app);

    loader.load("com/example/Sub").unwrap();

    let order = loader.clinit_order();
    // superclass <clinit> trước subclass; mỗi class đúng 1 lần.
    assert_eq!(
        order,
        vec!["com/example/Base".to_owned(), "com/example/Sub".to_owned()]
    );
    assert_eq!(loader.clinit_invocations("com/example/Base"), 1);
    assert_eq!(loader.clinit_invocations("com/example/Sub"), 1);
    // sequence tăng theo thứ tự phụ thuộc.
    let seqs: Vec<usize> = loader.clinit_log().iter().map(|r| r.sequence).collect();
    assert_eq!(seqs, vec![0, 1]);
}

#[test]
fn each_instance_has_own_class_table_and_clinit_count() {
    let c = app_class_bytes("com/example/Isolated", Some(JAVA_LANG_OBJECT), true);
    let jar_bytes = make_jar(&[("com/example/Isolated.class", &c)]);

    let mut a = ClassLoader::with_bundled_system_lib();
    a.set_application_jar_source(AppJar::from_bytes("a.jar", &jar_bytes).unwrap());
    let mut b = ClassLoader::with_bundled_system_lib();
    b.set_application_jar_source(AppJar::from_bytes("b.jar", &jar_bytes).unwrap());

    a.load("com/example/Isolated").unwrap();
    assert_eq!(a.clinit_invocations("com/example/Isolated"), 1);
    assert_eq!(a.class_count(), 2); // app + system Object
    // instance khác chưa nạp/chạy gì.
    assert_eq!(b.clinit_invocations("com/example/Isolated"), 0);
    assert_eq!(b.class_count(), 0);
    assert!(!b.is_loaded("com/example/Isolated"));

    // b chạy <clinit> 1 lần riêng; không ảnh hưởng a.
    b.load("com/example/Isolated").unwrap();
    assert_eq!(b.clinit_invocations("com/example/Isolated"), 1);
    assert_eq!(a.clinit_invocations("com/example/Isolated"), 1);
}

#[test]
fn class_without_clinit_is_not_in_clinit_log() {
    let c = app_class_bytes("com/example/NoClinit", Some(JAVA_LANG_OBJECT), false);
    let jar = make_jar(&[("com/example/NoClinit.class", &c)]);
    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(AppJar::from_bytes("x.jar", &jar).unwrap());
    loader.load("com/example/NoClinit").unwrap();
    assert_eq!(loader.clinit_invocations("com/example/NoClinit"), 0);
    assert!(
        !loader
            .clinit_order()
            .contains(&"com/example/NoClinit".to_owned())
    );
    // class vẫn nạp + khởi tạo.
    assert!(loader.is_loaded("com/example/NoClinit"));
}

#[test]
fn unknown_class_is_error_not_panic() {
    let mut loader = ClassLoader::with_bundled_system_lib();
    let err = loader.load("com/example/DoesNotExist").unwrap_err();
    assert!(err.to_string().contains("class not found"));
}
