fn main() {
    zen_windows_resource::embed(zen_windows_resource::Program {
        name: "GoGarden",
        binary: "gogarden",
        version_variable: "ZEN_BUILD_VERSION",
    });
}
