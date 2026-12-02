use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let shader_src = manifest_dir.join("../../shaders/raymarch.comp");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let shader_spv = out_dir.join("raymarch.comp.spv");

    println!("cargo:rerun-if-changed={}", shader_src.display());

    let status = Command::new("glslc")
        .args([
            "--target-env=vulkan1.3",
            "-O",
            shader_src.to_str().expect("Gecersiz shader yolu"),
            "-o",
            shader_spv.to_str().expect("Gecersiz cikti yolu"),
        ])
        .status()
        .expect("glslc calistirilamadi (sistemde glslc kurulu mu?)");

    assert!(
        status.success(),
        "Shader derleme basarisiz: {}",
        shader_src.display()
    );
}
