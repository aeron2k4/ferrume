//! `ferrume-cli`: CLI của FerruME.
//!
//! Phụ thuộc một chiều: `cli -> các crate dưới`.
//!
//! issue #3: `ferrume-cli classfile <FILE.class>` — đọc class file thật bằng
//! [`ferrume_jvm::classfile::ClassFile`] và **in cấu trúc** (magic/version,
//! constant pool, fields, methods, attributes; giữ StackMap). Không thực thi
//! bytecode, không class loader, không kiểm tra bytecode đầy đủ.
//!
//! File hỏng/cắt ngắn/magic sai → in lỗi có kiểu ra stderr, thoát khác 0; không panic.

use std::io::Write;
use std::process::ExitCode;

use ferrume_jvm::classfile::{
    AttributeInfo, AttributeKind, CLASS_FILE_MAGIC, ClassFile, ClassFileError, ConstantPool,
    CpEntry, StackMapTableFrame, VerificationType,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            let mut stderr = std::io::stderr();
            let _ = writeln!(stderr, "ferrume-cli: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let prog = args.first().map_or("ferrume-cli", String::as_str);

    let Some(command) = args.get(1) else {
        return Err(usage(prog));
    };

    match command.as_str() {
        "classfile" | "class" => {
            let path = args.get(2).ok_or_else(|| usage(prog))?;
            classfile_command(path)
        }
        // issue #6: chạy MIDlet Hello World headless, không mở cửa sổ.
        "run" => {
            let path = args.get(2).ok_or_else(|| usage(prog))?;
            let mut class = None;
            let mut window = false;
            let mut frame_limit = None;
            let mut rms_dir = None;
            let mut options = args[3..].iter();
            while let Some(option) = options.next() {
                match option.as_str() {
                    "--window" => window = true,
                    "--rms-dir" => {
                        rms_dir = Some(
                            options
                                .next()
                                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                                .ok_or("--rms-dir requires a directory")?
                                .as_str(),
                        );
                    }
                    "--frames" => {
                        let count = options
                            .next()
                            .ok_or("--frames requires a positive integer")?;
                        frame_limit = Some(
                            count
                                .parse::<u64>()
                                .ok()
                                .filter(|&value| value > 0)
                                .ok_or("--frames requires a positive integer")?,
                        );
                    }
                    value if !value.starts_with('-') && class.is_none() => class = Some(value),
                    value => return Err(format!("unknown run option '{value}'\n{}", usage(prog))),
                }
            }
            if frame_limit.is_some() && !window {
                return Err("--frames requires --window".into());
            }
            let options = window.then(|| ferrume_ui::WindowOptions {
                frame_limit,
                ..Default::default()
            });
            run_command(path, class, options, rms_dir)
        }
        "-h" | "--help" | "help" => {
            print!("{}", usage(prog));
            Ok(())
        }
        other => Err(format!("unknown command '{other}'\n{}", usage(prog))),
    }
}

fn usage(prog: &str) -> String {
    format!(
        "Usage:\n  {prog} classfile <FILE.class>   đọc + in cấu trúc class file\n  {prog} run <JAR|JAD|DIR|CLASS> [midlet-class] [--window] [--frames N] [--rms-dir DIR]   chạy MIDlet (mặc định headless)\n  {prog} help"
    )
}

fn classfile_command(path: &str) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read '{path}': {e}"))?;
    let class = ClassFile::parse(&bytes).map_err(|e| format_class_error(path, &e))?;
    let mut out = std::io::stdout().lock();
    print_class_file(&mut out, &class).map_err(|e| format!("write error: {e}"))?;
    Ok(())
}

fn format_class_error(path: &str, e: &ClassFileError) -> String {
    format!("'{path}': class file error: {e}")
}

/// `ferrume-cli run <JAR|JAD|DIR|CLASS> [midlet-class]`: run one MIDlet headless.
/// Add `--window` for the winit/wgpu display and `--frames N` for a finite run.
fn run_command(
    path: &str,
    class_arg: Option<&str>,
    window: Option<ferrume_ui::WindowOptions>,
    rms_dir: Option<&str>,
) -> Result<(), String> {
    use ferrume_jvm::classloader::{AppJar, ClassLoader, SystemClassLib};
    use ferrume_jvm::interpreter::Vm;
    use ferrume_midp::{MidletDescriptor, MidletManager};
    use std::path::{Path, PathBuf};

    let input = Path::new(path);
    let extension = input
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut jad_text = None;
    let appjar = if input.is_dir() {
        AppJar::from_dir(input).map_err(|e| e.to_string())?
    } else if extension == "jad" {
        let text = std::fs::read_to_string(input)
            .map_err(|e| format!("cannot read JAD '{}': {e}", input.display()))?;
        let jad = MidletDescriptor::from_sources(None, Some(&text)).map_err(|e| e.to_string())?;
        let jar_url = jad
            .attribute("MIDlet-Jar-URL")
            .ok_or_else(|| "JAD is missing MIDlet-Jar-URL".to_owned())?;
        if jar_url.contains("://") && !jar_url.starts_with("file://") {
            return Err(format!("remote MIDlet-Jar-URL is unsupported: {jar_url}"));
        }
        let jar_location = if let Some(file_url) = jar_url.strip_prefix("file://") {
            if !file_url.starts_with('/') {
                return Err(format!("unsupported file MIDlet-Jar-URL: {jar_url}"));
            }
            PathBuf::from(file_url)
        } else {
            PathBuf::from(jar_url)
        };
        let jar_path = if jar_location.is_absolute() {
            jar_location
        } else {
            input
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(jar_location)
        };
        jad_text = Some(text);
        AppJar::open(jar_path).map_err(|e| e.to_string())?
    } else if matches!(extension.as_str(), "jar" | "zip") {
        AppJar::open(input).map_err(|e| e.to_string())?
    } else {
        // Single class file input.
        let bytes = std::fs::read(input).map_err(|e| format!("cannot read '{path}': {e}"))?;
        let class = ClassFile::parse(&bytes).map_err(|e| format_class_error(path, &e))?;
        let name = class
            .this_class_name()
            .map_err(|e| e.to_string())?
            .to_string();
        let mut jar = AppJar::default();
        jar.insert(&name, bytes);
        jar
    };

    let explicit_class = class_arg
        .map(|s| s.trim().replace('.', "/"))
        .filter(|s| !s.is_empty());
    let descriptor = match MidletDescriptor::from_sources(appjar.manifest(), jad_text.as_deref()) {
        Ok(descriptor) => descriptor,
        Err(error) => {
            let class = explicit_class
                .clone()
                .or_else(|| appjar.class_names().next().map(str::to_owned));
            match class {
                Some(class) => MidletDescriptor::for_class(&class).map_err(|e| e.to_string())?,
                None => return Err(error.to_string()),
            }
        }
    };
    let descriptor = match explicit_class {
        Some(class) => descriptor
            .with_class_name(&class)
            .map_err(|e| e.to_string())?,
        None => descriptor,
    };

    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    loader.set_application_jar_source(appjar);
    let mixer = ferrume_audio::AudioMixer::new();
    let mut vm = Vm::new(&mut loader);
    vm.set_audio_mixer(mixer.handle());
    ferrume_midp::register_audio_natives(&mut vm);
    let mut manager = MidletManager::new(descriptor);
    if let Some(dir) = rms_dir {
        manager.set_rms_directory(dir).map_err(|e| e.to_string())?;
    }
    manager.start(&mut vm).map_err(|e| e.to_string())?;
    let display = ferrume_midp::lcdui::DisplayHandle::from_vm(&vm)
        .ok_or("MIDlet display was not installed")?;
    if let Some(mut options) = window {
        options.title = manager
            .descriptor()
            .attribute("MIDlet-Name")
            .unwrap_or("FerruME")
            .into();
        let result = ferrume_ui::run(&mut vm, display, options);
        let cleanup = manager.destroy(&mut vm, true).map_err(|e| e.to_string());
        result.and(cleanup)
    } else {
        display
            .pump(&mut vm, &mut ferrume_core::EventQueue::new(256))
            .map_err(|e| e.to_string())?;
        if !mixer.wait_until_idle(std::time::Duration::from_secs(601)) {
            return Err("audio playback did not finish within 10 minutes".to_owned());
        }
        Ok(())
    }
}

fn print_class_file(out: &mut impl Write, c: &ClassFile) -> std::io::Result<()> {
    let cp = &c.constant_pool;

    writeln!(out, "class file")?;
    writeln!(
        out,
        "  magic:           0x{CLASS_FILE_MAGIC:08X} (CAFEBABE)"
    )?;
    writeln!(out, "  minor_version:   {}", c.minor_version)?;
    writeln!(out, "  major_version:   {}", c.major_version)?;
    writeln!(
        out,
        "  access_flags:    0x{:04X}{}",
        c.access_flags.bits(),
        class_flag_str(c)
    )?;

    let this_name = c
        .this_class_name()
        .map_or_else(|_| "<?>".into(), |s| s.to_string());
    writeln!(out, "  this_class:      #{} ({this_name})", c.this_class)?;
    match (c.super_class, c.super_class_name()) {
        (Some(idx), Ok(Some(name))) => writeln!(out, "  super_class:     #{idx} ({name})")?,
        (Some(idx), _) => writeln!(out, "  super_class:     #{idx}")?,
        (None, _) => writeln!(out, "  super_class:     <none>")?,
    }

    writeln!(out, "  interfaces_count: {}", c.interfaces.len())?;
    for &idx in &c.interfaces {
        let name = cp
            .class_name(idx)
            .map_or_else(|_| "<?>".into(), |s| s.to_string());
        writeln!(out, "    interface #{idx} ({name})")?;
    }

    // ---- constant pool ----
    writeln!(out, "constant_pool_count: {}", cp.len())?;
    for (index, entry) in cp.iter() {
        if index == 0 || matches!(entry, CpEntry::Empty) {
            continue; // slot rỗng không in
        }
        writeln!(out, "  #{index} = {}", render_cp_entry(index, entry, cp))?;
    }

    // ---- fields ----
    writeln!(out, "fields_count: {}", c.fields.len())?;
    for (i, f) in c.fields.iter().enumerate() {
        let name = f.name(cp).map_or_else(|_| "<?>".into(), |s| s.to_string());
        let desc = f
            .descriptor(cp)
            .map_or_else(|_| "<?>".into(), |s| s.to_string());
        writeln!(
            out,
            "  field[{i}] 0x{:04X} {name} {desc}  (name_index=#{}, descriptor_index=#{})",
            f.access_flags.bits(),
            f.name_index,
            f.descriptor_index
        )?;
        print_attributes(out, &f.attributes, cp, "    ")?;
    }

    // ---- methods ----
    writeln!(out, "methods_count: {}", c.methods.len())?;
    for (i, m) in c.methods.iter().enumerate() {
        let name = m.name(cp).map_or_else(|_| "<?>".into(), |s| s.to_string());
        let desc = m
            .descriptor(cp)
            .map_or_else(|_| "<?>".into(), |s| s.to_string());
        writeln!(
            out,
            "  method[{i}] 0x{:04X} {name} {desc}  (name_index=#{}, descriptor_index=#{})",
            m.access_flags.bits(),
            m.name_index,
            m.descriptor_index
        )?;
        print_attributes(out, &m.attributes, cp, "    ")?;
    }

    // ---- class attributes ----
    writeln!(out, "attributes_count: {}", c.attributes.len())?;
    print_attributes(out, &c.attributes, cp, "  ")?;
    Ok(())
}

fn class_flag_str(c: &ClassFile) -> String {
    let mut s = String::new();
    let f = c.access_flags;
    let mut push = |name: &str, on: bool| {
        if on {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(name);
        }
    };
    push("ACC_PUBLIC", f.is_public());
    push("ACC_FINAL", f.is_final());
    push("ACC_SUPER", f.is_super());
    push("ACC_INTERFACE", f.is_interface());
    push("ACC_ABSTRACT", f.is_abstract());
    push("ACC_SYNTHETIC", f.is_synthetic());
    push("ACC_ANNOTATION", f.is_annotation());
    push("ACC_ENUM", f.is_enum());
    if s.is_empty() { s } else { format!(" [{s}]") }
}

fn render_cp_entry(index: usize, entry: &CpEntry, cp: &ConstantPool) -> String {
    let _ = (index, cp);
    match entry {
        CpEntry::Empty => "<empty>".to_string(),
        CpEntry::Utf8(s) => format!("CONSTANT_Utf8 \"{}\"", escape(s.as_str())),
        CpEntry::Integer(v) => format!("CONSTANT_Integer {v}"),
        CpEntry::Float(v) => format!("CONSTANT_Float {v}"),
        CpEntry::Long(v) => format!("CONSTANT_Long {v}"),
        CpEntry::Double(v) => format!("CONSTANT_Double {v}"),
        CpEntry::Class { name_index } => {
            let name = cp
                .utf8(*name_index)
                .map_or_else(|_| "<?>".into(), |s| s.to_string());
            format!("CONSTANT_Class name_index=#{name_index} ({name})")
        }
        CpEntry::String { string_index } => {
            let raw = cp
                .utf8(*string_index)
                .map_or_else(|_| "<?>".into(), |s| s.to_string());
            format!(
                "CONSTANT_String string_index=#{string_index} (value=\"{}\")",
                escape(&raw)
            )
        }
        CpEntry::Fieldref {
            class_index,
            name_and_type_index,
        } => render_ref("CONSTANT_Fieldref", *class_index, *name_and_type_index, cp),
        CpEntry::Methodref {
            class_index,
            name_and_type_index,
        } => render_ref("CONSTANT_Methodref", *class_index, *name_and_type_index, cp),
        CpEntry::InterfaceMethodref {
            class_index,
            name_and_type_index,
        } => render_ref(
            "CONSTANT_InterfaceMethodref",
            *class_index,
            *name_and_type_index,
            cp,
        ),
        CpEntry::NameAndType {
            name_index,
            descriptor_index,
        } => {
            let name = cp
                .utf8(*name_index)
                .map_or_else(|_| "<?>".into(), |s| s.to_string());
            let desc = cp
                .utf8(*descriptor_index)
                .map_or_else(|_| "<?>".into(), |s| s.to_string());
            format!(
                "CONSTANT_NameAndType name_index=#{name_index} ({name}) descriptor_index=#{descriptor_index} ({desc})"
            )
        }
        CpEntry::MethodHandle {
            reference_kind,
            reference_index,
        } => format!(
            "CONSTANT_MethodHandle reference_kind={reference_kind} reference_index=#{reference_index}"
        ),
        CpEntry::MethodType { descriptor_index } => {
            let desc = cp
                .utf8(*descriptor_index)
                .map_or_else(|_| "<?>".into(), |s| s.to_string());
            format!("CONSTANT_MethodType descriptor_index=#{descriptor_index} ({desc})")
        }
        CpEntry::Dynamic {
            bootstrap_method_attr_index,
            name_and_type_index,
        } => format!(
            "CONSTANT_Dynamic bootstrap_method_attr_index=#{bootstrap_method_attr_index} name_and_type_index=#{name_and_type_index}"
        ),
        CpEntry::InvokeDynamic {
            bootstrap_method_attr_index,
            name_and_type_index,
        } => format!(
            "CONSTANT_InvokeDynamic bootstrap_method_attr_index=#{bootstrap_method_attr_index} name_and_type_index=#{name_and_type_index}"
        ),
        CpEntry::Module { name_index } => format!("CONSTANT_Module name_index=#{name_index}"),
        CpEntry::Package { name_index } => format!("CONSTANT_Package name_index=#{name_index}"),
    }
}

fn render_ref(kind: &str, class_index: u16, name_and_type_index: u16, cp: &ConstantPool) -> String {
    let class = cp
        .class_name(class_index)
        .map_or_else(|_| "<?>".into(), |s| s.to_string());
    let (name, desc) = cp
        .name_and_type(name_and_type_index)
        .map(|nt| (nt.name.to_string(), nt.descriptor.to_string()))
        .unwrap_or_else(|_| ("<?>".into(), "<?>".into()));
    format!(
        "{kind} class_index=#{class_index} ({class}) name_and_type_index=#{name_and_type_index} ({name} {desc})"
    )
}

fn print_attributes(
    out: &mut impl Write,
    attrs: &[AttributeInfo],
    cp: &ConstantPool,
    indent: &str,
) -> std::io::Result<()> {
    for a in attrs {
        writeln!(
            out,
            "{indent}attribute {} (name_index=#{}, length={})",
            a.name,
            a.name_index,
            a.raw.len()
        )?;
        match &a.kind {
            AttributeKind::Code(code) => {
                writeln!(
                    out,
                    "{indent}  max_stack={} max_locals={}",
                    code.max_stack, code.max_locals
                )?;
                writeln!(
                    out,
                    "{indent}  code_length={} (bytecode raw, not verified/executed)",
                    code.code.len()
                )?;
                writeln!(
                    out,
                    "{indent}  exception_table_length={}",
                    code.exception_table.len()
                )?;
                for h in &code.exception_table {
                    let catch = if h.catch_type == 0 {
                        "<any>".to_string()
                    } else {
                        cp.class_name(h.catch_type)
                            .map_or_else(|_| "<?>".into(), |s| s.to_string())
                    };
                    writeln!(
                        out,
                        "{indent}    exception start_pc={} end_pc={} handler_pc={} catch_type={} ({catch})",
                        h.start_pc, h.end_pc, h.handler_pc, h.catch_type
                    )?;
                }
                // giữ StackMap
                if let Some(sm) = code.stack_map() {
                    writeln!(
                        out,
                        "{indent}  StackMap (CLDC) entries={}",
                        sm.entries.len()
                    )?;
                    for fr in &sm.entries {
                        writeln!(
                            out,
                            "{indent}    offset={} locals=[{}] stack=[{}]",
                            fr.offset,
                            render_vts(&fr.locals, cp),
                            render_vts(&fr.stack, cp)
                        )?;
                    }
                }
                if let Some(smt) = code.stack_map_table() {
                    writeln!(out, "{indent}  StackMapTable entries={}", smt.entries.len())?;
                    for fr in &smt.entries {
                        writeln!(out, "{indent}    {}", render_smt_frame(fr, cp))?;
                    }
                }
                let inner_indent = format!("{indent}  ");
                print_attributes(out, &code.attributes, cp, &inner_indent)?;
            }
            AttributeKind::ConstantValue {
                constantvalue_index,
            } => {
                writeln!(out, "{indent}  constantvalue_index=#{constantvalue_index}")?;
            }
            AttributeKind::Exceptions {
                exception_index_table,
            } => {
                let names: Vec<String> = exception_index_table
                    .iter()
                    .map(|&i| {
                        cp.class_name(i)
                            .map_or_else(|_| "<?>".into(), |s| s.to_string())
                    })
                    .collect();
                writeln!(out, "{indent}  exception_index_table={names:?}")?;
            }
            AttributeKind::StackMap(sm) => {
                writeln!(out, "{indent}  StackMap entries={}", sm.entries.len())?;
                for fr in &sm.entries {
                    writeln!(
                        out,
                        "{indent}    offset={} locals=[{}] stack=[{}]",
                        fr.offset,
                        render_vts(&fr.locals, cp),
                        render_vts(&fr.stack, cp)
                    )?;
                }
            }
            AttributeKind::StackMapTable(smt) => {
                writeln!(out, "{indent}  StackMapTable entries={}", smt.entries.len())?;
                for fr in &smt.entries {
                    writeln!(out, "{indent}    {}", render_smt_frame(fr, cp))?;
                }
            }
            AttributeKind::Unknown => {}
        }
    }
    Ok(())
}

fn render_vts(vts: &[VerificationType], cp: &ConstantPool) -> String {
    vts.iter()
        .map(|vt| render_vt(vt, cp))
        .collect::<Vec<_>>()
        .join(", ")
}

fn render_vt(vt: &VerificationType, cp: &ConstantPool) -> String {
    match vt {
        VerificationType::Top => "top".into(),
        VerificationType::Integer => "int".into(),
        VerificationType::Float => "float".into(),
        VerificationType::Double => "double".into(),
        VerificationType::Long => "long".into(),
        VerificationType::Null => "null".into(),
        VerificationType::UninitializedThis => "uninitializedThis".into(),
        VerificationType::Object { class_index } => {
            let name = cp
                .class_name(*class_index)
                .map_or_else(|_| "<?>".into(), |s| s.to_string());
            format!("Object({name})")
        }
        VerificationType::Uninitialized { offset } => format!("uninitialized({offset})"),
    }
}

fn render_smt_frame(fr: &StackMapTableFrame, cp: &ConstantPool) -> String {
    match fr {
        StackMapTableFrame::Same { offset_delta } => format!("same offset_delta={offset_delta}"),
        StackMapTableFrame::SameLocals1StackItem {
            offset_delta,
            stack,
        } => {
            format!(
                "same_locals_1_stack_item offset_delta={offset_delta} stack=[{}]",
                render_vt(stack, cp)
            )
        }
        StackMapTableFrame::Chop {
            offset_delta,
            chopped,
        } => {
            format!("chop offset_delta={offset_delta} chopped={chopped}")
        }
        StackMapTableFrame::Append {
            offset_delta,
            locals,
        } => {
            format!(
                "append offset_delta={offset_delta} locals=[{}]",
                render_vts(locals, cp)
            )
        }
        StackMapTableFrame::Full {
            offset_delta,
            locals,
            stack,
        } => format!(
            "full offset_delta={offset_delta} locals=[{}] stack=[{}]",
            render_vts(locals, cp),
            render_vts(stack, cp)
        ),
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
