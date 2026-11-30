fn main() {
    zen_windows_resource::embed(zen_windows_resource::Program {
        name: "JvmJizo",
        binary: "jvmjizo",
        version_variable: "ZEN_BUILD_VERSION",
    });
}
