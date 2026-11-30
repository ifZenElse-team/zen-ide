fn main() {
    zen_windows_resource::embed(zen_windows_resource::Program {
        name: "RustRonin",
        binary: "rustronin",
        version_variable: "ZEN_BUILD_VERSION",
    });
}
