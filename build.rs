use std::path::PathBuf;
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&kits)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();
    versions
        .into_iter()
        .map(|v| v.join("x64").join("rc.exe"))
        .find(|p| p.is_file())
}

fn main() {
    println!("cargo:rerun-if-changed=icon.rc");
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found; exe will use the default icon");
        return;
    };

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());

    // The version comes from Cargo.toml, so the installer can read it back
    // off the exe instead of keeping its own copy.
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut numbers = version.split('.').map(|part| {
        part.split('-')
            .next()
            .and_then(|n| n.parse::<u16>().ok())
            .unwrap_or(0)
    });
    let (major, minor, patch) = (
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
    );

    let icon = manifest.join("icon.ico");
    let script = out_dir.join("rusty-mind.rc");
    let contents = format!(
        "1 ICON \"{icon}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {major},{minor},{patch},0\n\
         PRODUCTVERSION {major},{minor},{patch},0\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
         \x20 BLOCK \"StringFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   BLOCK \"040904B0\"\n\
         \x20   BEGIN\n\
         \x20     VALUE \"FileDescription\", \"RustyMind\"\n\
         \x20     VALUE \"FileVersion\", \"{version}\"\n\
         \x20     VALUE \"ProductName\", \"RustyMind\"\n\
         \x20     VALUE \"ProductVersion\", \"{version}\"\n\
         \x20     VALUE \"CompanyName\", \"XenoWorx\"\n\
         \x20     VALUE \"OriginalFilename\", \"rusty-mind.exe\"\n\
         \x20   END\n\
         \x20 END\n\
         END\n",
        icon = icon.display().to_string().replace('\\', "\\\\"),
    );

    if std::fs::write(&script, contents).is_err() {
        println!("cargo:warning=could not write the resource script");
        return;
    }

    let res = out_dir.join("rusty-mind.res");

    let status = Command::new(&rc)
        .current_dir(&out_dir)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(&script)
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", res.display());
        }
        Ok(s) => println!("cargo:warning=rc.exe failed ({s}); exe will use the default icon"),
        Err(e) => println!("cargo:warning=could not run rc.exe ({e}); exe will use the default icon"),
    }
}
