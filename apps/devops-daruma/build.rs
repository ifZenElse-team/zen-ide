fn main() {
    zen_windows_resource::embed(zen_windows_resource::Program {
        name: "DevopsDaruma",
        binary: "devopsdaruma",
        version_variable: "ZEN_BUILD_VERSION",
    });
}
