use super::{Input, Result, error, process};
use crate::tools::files;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Launch {
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
    env: BTreeMap<String, String>,
}

impl Launch {
    pub(super) fn resolve(input: &Input) -> Result<Self> {
        let command = input
            .command
            .as_deref()
            .filter(|s| !s.is_empty() && s.trim() == *s && !s.chars().any(char::is_control))
            .ok_or("请填写本机程序名称或绝对路径")?;
        let args = input.args.clone().unwrap_or_default();
        let env = input.env.clone().unwrap_or_default();
        let mut keys = std::collections::BTreeSet::new();
        if args.iter().any(|v| v.contains('\0'))
            || env.iter().any(|(k, v)| {
                k.is_empty()
                    || k.contains('=')
                    || k.chars().any(char::is_control)
                    || v.contains('\0')
                    || !keys.insert(k.to_uppercase())
            })
        {
            return Err("请检查 MCP 启动参数和环境变量，变量名不能重复".into());
        }
        let cwd = input
            .cwd
            .clone()
            .or_else(std::env::home_dir)
            .ok_or("请指定 MCP 工作目录")?;
        let (program, args) = process::resolve(command, args)?;
        let launch = Self {
            program,
            args,
            cwd,
            env,
        };
        if serde_json::to_vec(&launch).map_err(error)?.len() > 32 * 1024 {
            return Err("MCP 启动配置超过 32 KiB".into());
        }
        Ok(launch)
    }

    pub(super) fn prepare(&self, dir: &Path) -> Result<process::Plan> {
        files::public_file(&self.cwd, dir)?;
        files::public_file(&self.program, dir)?;
        let mut plan = process::prepare(&self.program, &self.cwd, &self.args, true)?;
        plan.command.envs(&self.env);
        // Recheck every launch field without putting arguments or environment
        // values in a task's persisted approval or the model's tool catalog.
        let hash = Sha256::digest(serde_json::to_vec(self).map_err(error)?);
        plan.preview.push_str(&format!("\n启动配置 {hash:x}"));
        Ok(plan)
    }

    pub(super) fn protect(&self, name: &str) -> Result<String> {
        let bytes = serde_json::to_vec(self).map_err(error)?;
        transform(name, &bytes, true).map(|v| STANDARD.encode(v))
    }

    pub(super) fn open(name: &str, data: &str) -> Result<Self> {
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| "MCP 启动配置无效，请重新添加")?;
        serde_json::from_slice(&transform(name, &bytes, false)?)
            .map_err(|_| "MCP 启动配置无效，请重新添加".into())
    }
}

// Windows DPAPI protects the entire resolved launch record for this user.
// Bind it to the service name so moving a blob cannot redirect Bot grants.
fn transform(name: &str, data: &[u8], protect: bool) -> Result<Vec<u8>> {
    let blob = |v: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: v.len() as u32,
        pbData: v.as_ptr().cast_mut(),
    };
    let context = format!("Piu/MCP/stdio/{name}");
    let entropy = blob(context.as_bytes());
    let input = blob(data);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: inputs are bounded, read-only and live for the synchronous call.
    // On success DPAPI owns the output until we copy and free it with LocalFree.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err("Windows 无法保护或读取此 MCP 配置，请用当前账户重新添加".into());
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(bytes)
    }
}
