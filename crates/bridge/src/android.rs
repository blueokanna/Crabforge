use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    jni_mangle,
    objects::{JObject, JString},
};

#[jni_mangle("io.github.blueokanna.crabforge.MainActivity")]
pub fn initVerifier<'local>(
    mut env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    context: JObject<'local>,
    data_directory: JString<'local>,
) {
    env.with_env(|env| {
        let path = data_directory.try_to_string(env)?;
        if let Err(error) = crabforge_core::config::init_android_data_dir(path.into()) {
            return env.throw(error.to_string());
        }
        rustls_platform_verifier::android::init_with_env(env, context)
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}
