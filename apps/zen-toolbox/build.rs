fn main() {
    zen_windows_resource::embed(zen_windows_resource::Program {
        name: "Zen Toolbox",
        binary: "zen-toolbox",
        version_variable: "ZEN_BUILD_VERSION",
    });
}
