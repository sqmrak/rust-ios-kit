use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed={}", file!());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let assets = PathBuf::from(file!()).parent().unwrap().join("../gui/assets");
    for name in ["icon.rc", "icon.ico"] {
        println!("cargo:rerun-if-changed={}", assets.join(name).display());
    }
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let resource = out.join(if msvc { "icon.res" } else { "icon.o" });
    let compiler = env::var_os("RC").unwrap_or_else(|| if msvc { "rc" } else { "windres" }.into());
    let mut command = Command::new(compiler);
    command.current_dir(assets);
    if msvc {
        command.arg("/fo").arg(&resource).arg("icon.rc");
    } else {
        if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
            command.args(["-F", "pe-x86-64"]);
        }
        command.args(["-i", "icon.rc", "-O", "coff", "-o"]).arg(&resource);
    }
    let status = command.status().expect("cannot run the Windows resource compiler, set RC to its path");
    assert!(status.success(), "icon.rc failed to compile: {status}");
    println!("cargo:rustc-link-arg-bins={}", resource.display());
}
