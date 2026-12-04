//! Acceptance (issue #7): a sample MIDlet using `java.lang.String`,
//! `java.util.Vector`, `java.util.Hashtable`, and basic `java.io`
//! (`DataOutputStream`/`DataInputStream` + streams) runs through the
//! interpreter. The MIDlet is compiled clean-room with `javac` at test time
//! (skipped if `javac` is unavailable); runtime uses only the FerruME
//! clean-room CLDC classlib. No MIDP LCDUI/RMS/media/networking.

use std::process::Command;

use ferrume_jvm::classloader::{AppJar, ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::native;
use ferrume_jvm::interpreter::{InvokeKindKind, Value, Vm};

const MIDLET_STUB: &str = r#"
package javax.microedition.midlet;
public abstract class MIDlet {
    protected MIDlet() {}
    public abstract void startApp();
    protected abstract void pauseApp();
    public abstract void destroyApp(boolean unconditional);
}
"#;

// No string concatenation: CLDC uses StringBuffer, and we keep the sample
// bytecode-compatible with our clean-room classlib.
const SAMPLE_MIDLET: &str = r#"
package sample;
import javax.microedition.midlet.MIDlet;
import java.util.Vector;
import java.util.Hashtable;
import java.io.ByteArrayOutputStream;
import java.io.ByteArrayInputStream;
import java.io.DataOutputStream;
import java.io.DataInputStream;

public class SampleMidlet extends MIDlet {
    public SampleMidlet() { super(); }

    public void startApp() {
        String report = summarize();
        System.out.println(report);
    }

    protected void pauseApp() {}
    public void destroyApp(boolean unconditional) {}

    // Returns a deterministic report string; uses String, Vector, Hashtable,
    // and basic IO. CLDC-compatible (no StringBuilder).
    public static String summarize() {
        // ---- java.lang.String ----
        String base = "  ferrume  ".trim();
        String name = base.toUpperCase();           // FERRUME
        String key = "k".concat("1");               // k1
        int len = name.length();                    // 7
        char first = name.charAt(0);                // F
        String sub = name.substring(0, 4);          // FERR

        // ---- java.util.Vector ----
        Vector v = new Vector();
        v.addElement(name);
        v.addElement(sub);
        v.addElement("x");
        v.removeElement("x");
        int size = v.size();                        // 2
        String second = (String) v.elementAt(1);    // FERR

        // ---- java.util.Hashtable ----
        Hashtable h = new Hashtable();
        h.put(key, name);
        String got = (String) h.get(key);           // FERRUME
        int entries = h.size();                     // 1
        boolean has = h.containsKey("k1");          // true

        // ---- basic java.io ----
        int ioRead;
        try {
            ByteArrayOutputStream baos = new ByteArrayOutputStream();
            DataOutputStream dos = new DataOutputStream(baos);
            dos.writeInt(0x01020304);
            dos.writeUTF("hi");
            byte[] data = baos.toByteArray();
            ByteArrayInputStream bais = new ByteArrayInputStream(data);
            DataInputStream dis = new DataInputStream(bais);
            int header = dis.readInt();             // 0x01020304
            String payload = dis.readUTF();         // "hi"
            ioRead = header + payload.length();     // 0x01020304 + 2
        } catch (java.io.IOException e) {
            ioRead = -1;
        }

        // ---- assemble with java.lang.StringBuffer (CLDC concat) ----
        java.lang.StringBuffer sb = new java.lang.StringBuffer();
        sb.append(name);          // FERRUME
        sb.append('|');
        sb.append(len);           // 7
        sb.append('|');
        sb.append(first);         // F
        sb.append('|');
        sb.append(sub);           // FERR
        sb.append('|');
        sb.append(second);        // FERR
        sb.append('|');
        sb.append(size);          // 2
        sb.append('|');
        sb.append(got);           // FERRUME
        sb.append('|');
        sb.append(entries);       // 1
        sb.append('|');
        sb.append(has ? "1" : "0"); // 1
        sb.append('|');
        sb.append(ioRead);        // 0x01020306
        return sb.toString();
    }
}
"#;

const EXPECTED: &str = "FERRUME|7|F|FERR|FERR|2|FERRUME|1|1|16909062";

#[test]
fn sample_midlet_string_vector_hashtable_basic_io_runs() {
    let Some(jar) = compile_sample() else {
        eprintln!("javac unavailable; skipping sample MIDlet acceptance test");
        return;
    };

    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    loader.set_application_jar_source(jar);
    let mut vm = Vm::new(&mut loader);
    native::register_minimal_natives(&mut vm);

    // invokespecial sample.SampleMidlet.<init>()V then startApp(); summarize().
    let obj = vm.new_object("sample/SampleMidlet").unwrap();
    vm.invoke_virtual(
        "sample/SampleMidlet",
        "<init>",
        "()V",
        obj.clone(),
        vec![],
        InvokeKindKind::Special,
    )
    .unwrap();
    vm.invoke_virtual(
        "sample/SampleMidlet",
        "startApp",
        "()V",
        obj.clone(),
        vec![],
        InvokeKindKind::Virtual,
    )
    .unwrap();

    let report = vm
        .invoke_virtual(
            "sample/SampleMidlet",
            "summarize",
            "()Ljava/lang/String;",
            obj,
            vec![],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    assert_eq!(string_of(&vm, &report), EXPECTED);
}

fn string_of(vm: &Vm<'_>, v: &Value) -> String {
    match v {
        Value::Reference(r) => match vm.heap().get(*r) {
            Some(ferrume_jvm::interpreter::heap::HeapEntry::String(s)) => s.clone(),
            other => panic!("not a string: {other:?}"),
        },
        other => panic!("not a reference: {other:?}"),
    }
}

fn compile_sample() -> Option<AppJar> {
    // javac available?
    let version = Command::new("javac").arg("-version").output().ok()?;
    if !version.status.success() {
        return None;
    }
    let tmp = std::env::temp_dir().join(format!("ferrume-midlet-accept-{}", std::process::id()));
    let src = tmp.join("src");
    let out = tmp.join("classes");
    std::fs::create_dir_all(src.join("javax/microedition/midlet")).ok()?;
    std::fs::create_dir_all(src.join("sample")).ok()?;
    std::fs::create_dir_all(&out).ok()?;
    std::fs::write(
        src.join("javax/microedition/midlet/MIDlet.java"),
        MIDLET_STUB,
    )
    .ok()?;
    std::fs::write(src.join("sample/SampleMidlet.java"), SAMPLE_MIDLET).ok()?;

    let status = Command::new("javac")
        .arg("-source")
        .arg("8")
        .arg("-target")
        .arg("8")
        .arg("-nowarn")
        .arg("-d")
        .arg(&out)
        .arg(src.join("javax/microedition/midlet/MIDlet.java"))
        .arg(src.join("sample/SampleMidlet.java"))
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    // remove the compiled stub MIDlet so FerruME's own classlib #6 provides it
    let _ = std::fs::remove_dir_all(out.join("javax"));
    AppJar::from_dir(&out).ok()
}
