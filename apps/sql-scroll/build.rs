fn main() {
    zen_windows_resource::embed(zen_windows_resource::Program {
        name: "SqlScroll",
        binary: "sqlscroll",
        version_variable: "ZEN_BUILD_VERSION",
    });
}
