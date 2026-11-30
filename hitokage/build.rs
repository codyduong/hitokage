//! Build script for the `hitokage` binary.
//!
//! On Windows, copy the gvsbuild GTK4 runtime DLLs next to the freshly built
//! executable in `target/<profile>/`. The Windows loader searches an executable's
//! own directory *before* `PATH`, so co-locating the DLLs makes `cargo run` /
//! `cargo build` immune to a foreign GTK dependency (e.g. a different `iconv.dll`)
//! that happens to sit earlier on `PATH`.
//!
//! This does not affect `cargo install`, which builds in a temporary directory and
//! lifts out only the executable — the co-located DLLs are discarded. Distributed
//! builds ship the runtime app-locally via the WiX installer instead.

fn main() {
  println!("cargo:rerun-if-changed=build.rs");
  println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");

  #[cfg(windows)]
  copy_gtk_dlls();
}

/// Copy every `*.dll` from the GTK `bin` directory next to the built executable.
#[cfg(windows)]
fn copy_gtk_dlls() {
  use std::path::{Path, PathBuf};

  // Locate GTK via the same pkg-config metadata the `gtk4` crates use, so the DLL source
  // directory is never hardcoded. Use `pcfiledir` (where gtk4.pc really is), not `prefix`:
  // gvsbuild's .pc files hardcode the prefix they were built at, which is wrong once the
  // install is moved (e.g. the GTK that mise downloads).
  let pc_dir = match pkg_config::get_variable("gtk4", "pcfiledir") {
    Ok(dir) => PathBuf::from(dir),
    Err(e) => {
      println!("cargo:warning=hitokage: could not locate gtk4.pc via pkg-config ({e}); skipping GTK DLL copy");
      return;
    }
  };
  let gtk_bin = pc_dir.join("../../bin");
  if !gtk_bin.is_dir() {
    println!(
      "cargo:warning=hitokage: GTK bin directory {} does not exist; skipping GTK DLL copy",
      gtk_bin.display()
    );
    return;
  }

  // OUT_DIR is `target/<...>/build/<pkg>-<hash>/out`; the executable lives in the
  // profile directory three levels up (`target/<profile>` or `target/<triple>/<profile>`).
  let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR is set by cargo for build scripts");
  let profile_dir = Path::new(&out_dir)
    .ancestors()
    .nth(3)
    .expect("OUT_DIR follows the target/<profile>/build/<pkg>/out layout");

  let entries = match std::fs::read_dir(&gtk_bin) {
    Ok(entries) => entries,
    Err(e) => {
      println!(
        "cargo:warning=hitokage: could not read {} ({e}); skipping GTK DLL copy",
        gtk_bin.display()
      );
      return;
    }
  };

  for entry in entries.flatten() {
    let src = entry.path();
    if src
      .extension()
      .and_then(|e| e.to_str())
      .map(|e| e.eq_ignore_ascii_case("dll"))
      != Some(true)
    {
      continue;
    }
    let Some(name) = src.file_name() else {
      continue;
    };
    let dst = profile_dir.join(name);

    // Skip files that already match, to keep incremental builds cheap.
    if let (Ok(src_meta), Ok(dst_meta)) = (src.metadata(), dst.metadata()) {
      if src_meta.len() == dst_meta.len() {
        continue;
      }
    }
    if let Err(e) = std::fs::copy(&src, &dst) {
      println!(
        "cargo:warning=hitokage: failed to copy {} -> {} ({e})",
        src.display(),
        dst.display()
      );
    }
  }
}
