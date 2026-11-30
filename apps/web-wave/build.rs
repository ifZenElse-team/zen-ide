fn main() {
    zen_windows_resource::embed(zen_windows_resource::Program {
        name: "WebWave",
        binary: "webwave",
        version_variable: "ZEN_BUILD_VERSION",
    });
}
