use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use elemental_core::{
    runtime::provider::RuntimeProviderList,
    storage::layout::{Layout, Layoutable},
};
use elemental_driver::families::version_json::{
    BaseInstanceLayout, UnisolatedInstanceLayout, VersionJsonInstanceResource,
};
use elemental_launcher::{LaunchOptions, Launcher};

mod common;

use common::addon::{
    FakeRuntimeProvider, seed_local_vanilla_instance, setup_fake_java_17, test_credential,
};

const METADATA_WITH_GAME_DIR: &str = r#"{
  "arguments": {
    "game": ["--username", "${auth_player_name}", "--gameDir", "${game_directory}"],
    "jvm": ["-Xmx1G"]
  },
  "assetIndex": {
    "id": "1.20",
    "sha1": "",
    "size": 0,
    "totalSize": 0,
    "url": "https://example.invalid/assets.json"
  },
  "assets": "1.20",
  "complianceLevel": 0,
  "downloads": {
    "client": {
      "sha1": "",
      "size": 0,
      "url": "https://example.invalid/client.jar"
    }
  },
  "id": "1.20.1",
  "javaVersion": {
    "component": "java-runtime-gamma",
    "majorVersion": 17
  },
  "libraries": [],
  "mainClass": "net.minecraft.client.main.Main",
  "minimumLauncherVersion": 21,
  "releaseTime": "2024-01-01T00:00:00Z",
  "time": "2024-01-01T00:00:00Z",
  "type": "release"
}"#;

#[derive(Debug, Clone, Copy)]
enum HostResource {
    Screenshots,
    Mods,
    Icon,
}

#[derive(Debug, Clone, Default)]
struct HostUnisolatedLayout;

impl Layout<VersionJsonInstanceResource> for HostUnisolatedLayout {
    fn get_resource(
        &self,
        root: &Path,
        parent: Option<&Path>,
        resource: &VersionJsonInstanceResource,
    ) -> Option<PathBuf> {
        UnisolatedInstanceLayout.get_resource(root, parent, resource)
    }
}

impl Layout<HostResource> for HostUnisolatedLayout {
    fn get_resource(
        &self,
        root: &Path,
        parent: Option<&Path>,
        resource: &HostResource,
    ) -> Option<PathBuf> {
        let game_dir = self.get_resource(root, parent, &VersionJsonInstanceResource::GameDir)?;
        match resource {
            HostResource::Screenshots => Some(game_dir.join("screenshots")),
            HostResource::Mods => Some(game_dir.join("mods")),
            HostResource::Icon => Some(root.join(".host").join("icon.png")),
        }
    }
}

fn game_dir_arg(args: &[String]) -> &str {
    args.windows(2)
        .find_map(|pair| (pair[0] == "--gameDir").then_some(pair[1].as_str()))
        .expect("--gameDir argument must be present")
}

#[tokio::test]
async fn instance_layout_controls_isolation_and_supports_host_resources() {
    let root = common::temp_root("elemental-instance-layout");
    let java_home = setup_fake_java_17(&root);
    let json_path = seed_local_vanilla_instance(&root, "layout-inst");
    fs::write(&json_path, METADATA_WITH_GAME_DIR).unwrap();
    let credential = test_credential().await;

    // 1. Default isolated layout: --gameDir and cwd == version_root
    let isolated_providers: RuntimeProviderList = vec![Arc::new(FakeRuntimeProvider {
        runtime_root: java_home.clone(),
    })];
    let isolated_launcher = Launcher::builder()
        .storage_root(&root)
        .runtime_providers(isolated_providers)
        .build();
    let inspected = isolated_launcher
        .inspect_instance("layout-inst".to_owned())
        .await
        .unwrap()
        .unwrap();
    let loaded = isolated_launcher.load_instance(inspected).await.unwrap();
    let version_root = loaded.instance_root().to_path_buf();
    let isolated_cmd = isolated_launcher
        .scope()
        .build_launch_command(&loaded, &credential, &LaunchOptions::default())
        .await
        .unwrap();
    assert_eq!(
        PathBuf::from(game_dir_arg(&isolated_cmd.game_arguments)),
        version_root
    );
    assert_eq!(isolated_cmd.cwd.as_deref(), Some(version_root.as_path()));

    // 2. Host layout implementing both VersionJsonInstanceResource (unisolated) & HostResource
    let host_providers: RuntimeProviderList = vec![Arc::new(FakeRuntimeProvider {
        runtime_root: java_home,
    })];
    let host_launcher = Launcher::builder()
        .storage_root(&root)
        .runtime_providers(host_providers)
        .instance_layout(HostUnisolatedLayout)
        .build();
    let inspected = host_launcher
        .inspect_instance("layout-inst".to_owned())
        .await
        .unwrap()
        .unwrap();
    let loaded = host_launcher.load_instance(inspected).await.unwrap();
    let unisolated_cmd = host_launcher
        .scope()
        .build_launch_command(&loaded, &credential, &LaunchOptions::default())
        .await
        .unwrap();

    // GameDir & cwd resolve to .minecraft (parent root), while version artifacts stay in version_root
    assert_eq!(
        PathBuf::from(game_dir_arg(&unisolated_cmd.game_arguments)),
        root
    );
    assert_eq!(unisolated_cmd.cwd.as_deref(), Some(root.as_path()));
    assert_eq!(
        loaded
            .version()
            .try_get_resource(VersionJsonInstanceResource::Metadata)
            .unwrap(),
        version_root.join("layout-inst.json")
    );

    // Host extended resources rebind cleanly while preserving both version_root and parent root
    let host_view = loaded.version().with_layout(HostUnisolatedLayout);
    assert_eq!(
        host_view
            .try_get_resource(HostResource::Screenshots)
            .unwrap(),
        root.join("screenshots")
    );
    assert_eq!(
        host_view.try_get_resource(HostResource::Mods).unwrap(),
        root.join("mods")
    );
    assert_eq!(
        host_view.try_get_resource(HostResource::Icon).unwrap(),
        version_root.join(".host").join("icon.png")
    );

    // Verify BaseInstanceLayout still resolves GameDir to version_root
    assert_eq!(
        loaded
            .version()
            .with_layout(BaseInstanceLayout)
            .try_get_resource(VersionJsonInstanceResource::GameDir)
            .unwrap(),
        version_root
    );

    common::remove(&root);
}
