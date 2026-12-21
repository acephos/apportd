//! Reads the app's version from AndroidManifest.xml, so the app and its package never disagree.
fn main() {
    println!("cargo:rerun-if-changed=AndroidManifest.xml");
    println!("cargo:rerun-if-env-changed=APPORTD_HOST");
    let m = std::fs::read_to_string("AndroidManifest.xml").expect("AndroidManifest.xml");
    let attr = |name: &str| {
        let at = m.find(&format!("{name}=\"")).unwrap_or_else(|| panic!("no {name}")) + name.len() + 2;
        m[at..at + m[at..].find('"').unwrap()].to_owned()
    };
    println!("cargo:rustc-env=APPORTD_CODE={}", attr("android:versionCode"));
    println!("cargo:rustc-env=APPORTD_NAME={}", attr("android:versionName"));
}
