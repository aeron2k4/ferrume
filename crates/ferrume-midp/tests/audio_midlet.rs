use std::process::Command;

use ferrume_audio::AudioMixer;
use ferrume_jvm::classloader::{AppJar, ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::native;
use ferrume_jvm::interpreter::{InvokeKindKind, Vm};

const MIDLET_STUB: &str = r#"
package javax.microedition.midlet;
public abstract class MIDlet {
    protected MIDlet() {}
    public abstract void startApp();
    protected abstract void pauseApp();
    public abstract void destroyApp(boolean unconditional);
}
"#;

const PLAYER_STUB: &str = r#"
package javax.microedition.media;
public interface Player {
    void start();
    void stop();
    void close();
}
"#;

const MANAGER_STUB: &str = r#"
package javax.microedition.media;
import java.io.InputStream;
public class Manager {
    public static native Player createPlayer(InputStream stream, String type);
}
"#;

const AUDIO_MIDLET: &str = r#"
package sample;
import java.io.ByteArrayInputStream;
import javax.microedition.media.Manager;
import javax.microedition.media.Player;
import javax.microedition.midlet.MIDlet;

public class AudioMidlet extends MIDlet {
    public AudioMidlet() { super(); }
    public void startApp() {
        byte[] wav = new byte[] {
            82,73,70,70,40,0,0,0,87,65,86,69,102,109,116,32,
            16,0,0,0,1,0,1,0,64,31,0,0,64,31,0,0,
            1,0,8,0,100,97,116,97,4,0,0,0,0,64,(byte)128,(byte)192
        };
        Player wave = Manager.createPlayer(new ByteArrayInputStream(wav), "audio/x-wav");
        wave.start();
        wave.stop();

        byte[] midi = new byte[] {
            77,84,104,100,0,0,0,6,0,0,0,1,0,96,77,84,114,107,
            0,0,0,12,0,(byte)144,69,96,96,(byte)128,69,0,0,(byte)255,47,0
        };
        Player music = Manager.createPlayer(new ByteArrayInputStream(midi), "audio/midi");
        music.start();
        int checksum = 0;
        for (int i = 0; i < 10000; i++) checksum += i;
    }
    protected void pauseApp() {}
    public void destroyApp(boolean unconditional) {}
}
"#;

#[test]
fn midlet_queues_wav_and_midi_without_waiting_for_mixer() {
    let Some(jar) = compile_sample() else {
        eprintln!("skipping audio MIDlet test: javac unavailable");
        return;
    };

    let mixer = AudioMixer::with_queue_capacity(16);
    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    loader.set_application_jar_source(jar);
    let mut vm = Vm::new(&mut loader);
    vm.set_audio_mixer(mixer.handle());
    native::register_minimal_natives(&mut vm);
    ferrume_midp::register_audio_natives(&mut vm);

    let midlet_class = "sample/AudioMidlet";
    let midlet = vm.new_object(midlet_class).expect("allocate MIDlet");
    vm.invoke_virtual(
        midlet_class,
        "<init>",
        "()V",
        midlet.clone(),
        Vec::new(),
        InvokeKindKind::Special,
    )
    .expect("construct MIDlet");
    vm.invoke_virtual(
        midlet_class,
        "startApp",
        "()V",
        midlet,
        Vec::new(),
        InvokeKindKind::Virtual,
    )
    .expect("run MIDlet audio sample");

    assert_eq!(mixer.stats().accepted_commands, 3);
    assert_eq!(mixer.stats().dropped_commands, 0);
    assert!(mixer.wait_until_idle(std::time::Duration::from_secs(2)));
    assert_eq!(mixer.stats().processed_commands, 3);
}

fn compile_sample() -> Option<AppJar> {
    if !Command::new("javac")
        .arg("-version")
        .output()
        .ok()?
        .status
        .success()
    {
        return None;
    }
    let root = std::env::temp_dir().join(format!("ferrume-audio-midlet-{}", std::process::id()));
    let source = root.join("src");
    let output = root.join("classes");
    std::fs::create_dir_all(source.join("javax/microedition/midlet")).ok()?;
    std::fs::create_dir_all(source.join("javax/microedition/media")).ok()?;
    std::fs::create_dir_all(source.join("sample")).ok()?;
    std::fs::create_dir_all(&output).ok()?;
    std::fs::write(
        source.join("javax/microedition/midlet/MIDlet.java"),
        MIDLET_STUB,
    )
    .ok()?;
    std::fs::write(
        source.join("javax/microedition/media/Player.java"),
        PLAYER_STUB,
    )
    .ok()?;
    std::fs::write(
        source.join("javax/microedition/media/Manager.java"),
        MANAGER_STUB,
    )
    .ok()?;
    std::fs::write(source.join("sample/AudioMidlet.java"), AUDIO_MIDLET).ok()?;

    let status = Command::new("javac")
        .args(["-source", "8", "-target", "8", "-nowarn", "-d"])
        .arg(&output)
        .arg(source.join("javax/microedition/midlet/MIDlet.java"))
        .arg(source.join("javax/microedition/media/Player.java"))
        .arg(source.join("javax/microedition/media/Manager.java"))
        .arg(source.join("sample/AudioMidlet.java"))
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    std::fs::remove_dir_all(output.join("javax")).ok()?;
    let jar = AppJar::from_dir(&output).ok();
    let _ = std::fs::remove_dir_all(root);
    jar
}
