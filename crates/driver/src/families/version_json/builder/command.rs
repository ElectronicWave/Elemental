use elemental_core::{launcher::command::LaunchCommand, storage::layout::Layoutable};

use crate::{
    error::{Error, Result},
    families::version_json::{
        VersionJsonInstanceResource, classpath::resolve_classpath, extensions::PistonMetaDataExt,
        rules::VersionJsonRuleContext, storage::VersionJsonMetadataStorageExt,
        variables::LaunchContextPaths,
    },
};

use super::{VersionJsonLaunchBuilder, arguments, paths::LaunchPaths};

impl VersionJsonLaunchBuilder {
    pub fn build_command(mut self) -> Result<LaunchCommand> {
        let metadata = match self.metadata_override.take() {
            Some(metadata) => metadata,
            None => self
                .version
                .metadata()
                .map_err(|source| Error::ReadVersionMetadata {
                    source: Box::new(source),
                })?,
        };
        let rule_context = VersionJsonRuleContext::current();
        let version_name = self
            .version
            .name()
            .ok_or_else(|| Error::MissingVersionName {
                path: self.version.path.clone(),
            })?;
        // The builder is public and can be used without the readiness checks.
        let version_jar = self
            .version
            .try_get_resource(VersionJsonInstanceResource::Jar)?;
        if !version_jar.exists() {
            return Err(Error::VersionJarMissing { path: version_jar });
        }
        let paths = LaunchPaths::resolve(&self.version)?;

        self.inner.populate_launch_context(
            &metadata,
            &self.credential,
            version_name,
            LaunchContextPaths {
                game_directory: &paths.game_directory,
                assets_root: &paths.assets_root,
                libraries_root: &paths.libraries_root,
                natives_directory: &paths.natives_directory,
            },
        );

        let raw_jvm_arguments = metadata.jvm_arguments(&rule_context);
        let module_path_entries =
            arguments::collect_module_path_entries(&self.inner, raw_jvm_arguments.as_slice())?;
        let classpath = resolve_classpath(
            &self.version,
            &metadata,
            &rule_context,
            &module_path_entries,
        )?;
        self.inner.apply_classpath(classpath);

        let jvm_arguments = arguments::build_jvm_arguments(
            &self.version,
            &self.inner,
            &self.extra_jvm_arguments,
            &metadata,
            raw_jvm_arguments,
        )?;
        let game_arguments = self.build_game_arguments(&metadata, &rule_context)?;

        Ok(LaunchCommand::new(
            self.runtime,
            jvm_arguments,
            metadata.main_class.clone(),
            game_arguments,
        )
        .with_cwd(paths.game_directory))
    }
}
