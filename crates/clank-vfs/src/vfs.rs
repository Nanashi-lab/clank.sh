use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

use crate::error::VfsError;
use crate::log_fs::{LogBuffer, LogEvent};
use crate::metadata::VfsMetadata;
use crate::node::{DirGenerator, FileGenerator, VfsNode};
use crate::passthrough;
use crate::proc_fs;

/// Default log buffer capacity (10,000 events).
const DEFAULT_LOG_CAPACITY: usize = 10_000;

/// Acquire a read lock on the process table with retry.
///
/// Uses `try_read()` to avoid blocking the tokio runtime thread.
/// Retries a few times with yielding to handle brief contention.
macro_rules! acquire_process_table_read {
    ($table:ident) => {{
        let mut result = Err(VfsError::IoError(std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "process table lock contention",
        )));
        for i in 0..1000 {
            match $table.try_read() {
                Ok(guard) => {
                    result = Ok(guard);
                    break;
                }
                Err(_) => {
                    if i % 10 == 0 {
                        std::thread::sleep(std::time::Duration::from_micros(100));
                    } else {
                        std::thread::yield_now();
                    }
                }
            }
        }
        result
    }};
}

/// A directory entry returned by readdir.
#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// The virtual filesystem tree.
///
/// Holds the root node, log buffers, and passthrough directory mappings.
/// All operations are synchronous -- the tree uses `std::sync::RwLock`
/// for log buffers (read-heavy, no async needed).
pub struct Vfs {
    root: VfsNode,
    log_buffers: HashMap<String, Arc<RwLock<LogBuffer>>>,
    home_dir: PathBuf,
    tmp_dir: PathBuf,
    /// Current PID for /proc/self resolution. Set per-command by the execution layer.
    current_pid: AtomicU32,
}

impl std::fmt::Debug for Vfs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vfs")
            .field("home_dir", &self.home_dir)
            .field("tmp_dir", &self.tmp_dir)
            .finish()
    }
}

impl Vfs {
    /// Create a new VFS with the full Linux-like root layout.
    ///
    /// - `/bin/`  -> StaticDir (empty, ready for Phase 6)
    /// - `/dev/`  -> StaticDir with null, stdin, stdout, stderr
    /// - `/etc/`  -> StaticDir (empty)
    /// - `/home/` -> Passthrough to real home parent (e.g. `/home/` on Linux)
    /// - `/mnt/`  -> StaticDir (empty, reserved)
    /// - `/proc/` -> DynamicDir (ProcRoot)
    /// - `/tmp/`  -> Passthrough to real temp directory
    /// - `/usr/`  -> StaticDir with nested structure
    /// - `/var/`  -> StaticDir with /var/log/ containing log files
    pub fn new(home_dir: PathBuf, tmp_dir: PathBuf) -> Self {
        let mut root_children = BTreeMap::new();

        // /bin/ - dynamic dir populated from ManifestRegistry
        root_children.insert(
            "bin".to_string(),
            VfsNode::DynamicDir {
                generator: DirGenerator::BinCommands,
            },
        );

        // /dev/ - device nodes
        let mut dev_children = BTreeMap::new();
        dev_children.insert("null".to_string(), VfsNode::DevNull);
        dev_children.insert("stdin".to_string(), VfsNode::DevStdin);
        dev_children.insert("stdout".to_string(), VfsNode::DevStdout);
        dev_children.insert("stderr".to_string(), VfsNode::DevStderr);
        root_children.insert(
            "dev".to_string(),
            VfsNode::StaticDir {
                children: dev_children,
            },
        );

        // /etc/ - empty static dir
        root_children.insert(
            "etc".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );

        // /home/ - passthrough to real home
        root_children.insert(
            "home".to_string(),
            VfsNode::Passthrough {
                real_path: home_dir.clone(),
            },
        );

        // /mnt/ - empty static dir (reserved)
        root_children.insert(
            "mnt".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );

        // /proc/ - dynamic dir
        root_children.insert(
            "proc".to_string(),
            VfsNode::DynamicDir {
                generator: DirGenerator::ProcRoot,
            },
        );

        // /tmp/ - passthrough to real temp
        root_children.insert(
            "tmp".to_string(),
            VfsNode::Passthrough {
                real_path: tmp_dir.clone(),
            },
        );

        // /usr/ - nested static structure
        let mut usr_children = BTreeMap::new();
        usr_children.insert(
            "bin".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );
        let mut usr_local = BTreeMap::new();
        usr_local.insert(
            "bin".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );
        usr_children.insert(
            "local".to_string(),
            VfsNode::StaticDir {
                children: usr_local,
            },
        );
        let mut usr_lib = BTreeMap::new();
        let mut mcp_children = BTreeMap::new();
        mcp_children.insert(
            "bin".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );
        usr_lib.insert(
            "mcp".to_string(),
            VfsNode::StaticDir {
                children: mcp_children,
            },
        );
        let mut agents_children = BTreeMap::new();
        agents_children.insert(
            "bin".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );
        usr_lib.insert(
            "agents".to_string(),
            VfsNode::StaticDir {
                children: agents_children,
            },
        );
        let mut prompts_children = BTreeMap::new();
        prompts_children.insert(
            "bin".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );
        usr_lib.insert(
            "prompts".to_string(),
            VfsNode::StaticDir {
                children: prompts_children,
            },
        );
        usr_children.insert("lib".to_string(), VfsNode::StaticDir { children: usr_lib });
        let mut share_children = BTreeMap::new();
        share_children.insert(
            "skills".to_string(),
            VfsNode::StaticDir {
                children: BTreeMap::new(),
            },
        );
        usr_children.insert(
            "share".to_string(),
            VfsNode::StaticDir {
                children: share_children,
            },
        );
        root_children.insert(
            "usr".to_string(),
            VfsNode::StaticDir {
                children: usr_children,
            },
        );

        // /var/ - with /var/log/ containing log files
        let mut var_log_children = BTreeMap::new();
        var_log_children.insert(
            "shell.log".to_string(),
            VfsNode::LogFile {
                buffer_name: "shell".to_string(),
            },
        );
        var_log_children.insert(
            "http.log".to_string(),
            VfsNode::LogFile {
                buffer_name: "http".to_string(),
            },
        );
        var_log_children.insert(
            "mcp.log".to_string(),
            VfsNode::LogFile {
                buffer_name: "mcp".to_string(),
            },
        );
        var_log_children.insert(
            "ops.log".to_string(),
            VfsNode::LogFile {
                buffer_name: "ops".to_string(),
            },
        );
        let mut var_children = BTreeMap::new();
        var_children.insert(
            "log".to_string(),
            VfsNode::StaticDir {
                children: var_log_children,
            },
        );
        root_children.insert(
            "var".to_string(),
            VfsNode::StaticDir {
                children: var_children,
            },
        );

        // Initialize log buffers
        let mut log_buffers = HashMap::new();
        for name in &["shell", "http", "mcp", "ops"] {
            log_buffers.insert(
                name.to_string(),
                Arc::new(RwLock::new(LogBuffer::new(DEFAULT_LOG_CAPACITY))),
            );
        }

        Self {
            root: VfsNode::StaticDir {
                children: root_children,
            },
            log_buffers,
            home_dir,
            tmp_dir,
            current_pid: AtomicU32::new(1),
        }
    }

    /// Set the current PID for /proc/self resolution.
    pub fn set_current_pid(&self, pid: u32) {
        self.current_pid.store(pid, Ordering::Relaxed);
    }

    /// Get the current PID for /proc/self resolution.
    pub fn current_pid(&self) -> u32 {
        self.current_pid.load(Ordering::Relaxed)
    }

    /// Resolve a virtual path to a reference of the node in the tree.
    ///
    /// For DynamicDir nodes, returns a synthesized ResolvedNode.
    /// For Symlink nodes, follows the target.
    pub fn resolve(&self, path: &str) -> Result<ResolvedNode, VfsError> {
        let path = normalize_path(path);
        if path == "/" {
            return Ok(ResolvedNode::Dir);
        }

        let components: Vec<&str> = path.split('/').filter(|c| !c.is_empty()).collect();
        self.resolve_components(&self.root, &components, &path)
    }

    fn resolve_components(
        &self,
        node: &VfsNode,
        components: &[&str],
        full_path: &str,
    ) -> Result<ResolvedNode, VfsError> {
        if components.is_empty() {
            return Ok(self.node_to_resolved(node));
        }

        match node {
            VfsNode::StaticDir { children } => {
                let child_name = components[0];
                if let Some(child) = children.get(child_name) {
                    if components.len() == 1 {
                        // Handle symlinks
                        if let VfsNode::Symlink { target } = child {
                            return self.resolve(target);
                        }
                        Ok(self.node_to_resolved(child))
                    } else {
                        // Handle symlinks in path
                        if let VfsNode::Symlink { target } = child {
                            let remaining: String = components[1..].join("/");
                            return self.resolve(&format!("{target}/{remaining}"));
                        }
                        self.resolve_components(child, &components[1..], full_path)
                    }
                } else {
                    Err(VfsError::NotFound(full_path.to_string()))
                }
            }
            VfsNode::DynamicDir { generator } => {
                self.resolve_dynamic(generator, components, full_path)
            }
            VfsNode::Passthrough { real_path } => {
                // Remaining components are delegated to real FS
                let subpath: String = components.join("/");
                let real = real_path.join(&subpath);
                if real.exists() {
                    if real.is_dir() {
                        Ok(ResolvedNode::PassthroughDir {
                            real_path: real_path.clone(),
                            subpath,
                        })
                    } else {
                        Ok(ResolvedNode::PassthroughFile {
                            real_path: real_path.clone(),
                            subpath,
                        })
                    }
                } else {
                    Err(VfsError::NotFound(full_path.to_string()))
                }
            }
            _ => Err(VfsError::NotADirectory(full_path.to_string())),
        }
    }

    fn resolve_dynamic(
        &self,
        generator: &DirGenerator,
        components: &[&str],
        full_path: &str,
    ) -> Result<ResolvedNode, VfsError> {
        match generator {
            DirGenerator::ProcRoot => {
                let child_name = components[0];

                // Handle /proc/self -> redirect to current PID
                if child_name == "self" {
                    let current = self.current_pid();
                    let redirected = format!("/proc/{current}");
                    if components.len() == 1 {
                        return self.resolve(&redirected);
                    } else {
                        let remaining: String = components[1..].join("/");
                        return self.resolve(&format!("{redirected}/{remaining}"));
                    }
                }

                // Handle /proc/clank/
                if child_name == "clank" {
                    if components.len() == 1 {
                        return Ok(ResolvedNode::Dir);
                    }
                    return self.resolve_dynamic(
                        &DirGenerator::ProcClank,
                        &components[1..],
                        full_path,
                    );
                }

                // Handle /proc/<pid>/
                if let Ok(pid) = child_name.parse::<u32>() {
                    if components.len() == 1 {
                        return Ok(ResolvedNode::Dir);
                    }
                    return self.resolve_dynamic(
                        &DirGenerator::ProcPid(pid),
                        &components[1..],
                        full_path,
                    );
                }

                Err(VfsError::NotFound(full_path.to_string()))
            }
            DirGenerator::ProcPid(pid) => {
                if components.is_empty() {
                    return Ok(ResolvedNode::Dir);
                }
                let file_name = components[0];
                match file_name {
                    "status" => Ok(ResolvedNode::ComputedFile {
                        generator: FileGenerator::ProcStatus(*pid),
                    }),
                    "cmdline" => Ok(ResolvedNode::ComputedFile {
                        generator: FileGenerator::ProcCmdline(*pid),
                    }),
                    "environ" => Ok(ResolvedNode::ComputedFile {
                        generator: FileGenerator::ProcEnviron(*pid),
                    }),
                    _ => Err(VfsError::NotFound(full_path.to_string())),
                }
            }
            DirGenerator::ProcClank => {
                if components.is_empty() {
                    return Ok(ResolvedNode::Dir);
                }
                let file_name = components[0];
                match file_name {
                    "system-prompt" => Ok(ResolvedNode::ComputedFile {
                        generator: FileGenerator::SystemPrompt,
                    }),
                    _ => Err(VfsError::NotFound(full_path.to_string())),
                }
            }
            DirGenerator::BinCommands => {
                if components.is_empty() {
                    return Ok(ResolvedNode::Dir);
                }
                let cmd_name = components[0];
                if components.len() == 1 {
                    // Check if command exists in ManifestRegistry
                    if let Some(reg) = clank_manifest::try_registry() {
                        let guard = reg.read().unwrap_or_else(|p| p.into_inner());
                        if guard.contains(cmd_name) {
                            return Ok(ResolvedNode::ComputedFile {
                                generator: FileGenerator::BinCommand(cmd_name.to_string()),
                            });
                        }
                    }
                }
                Err(VfsError::NotFound(full_path.to_string()))
            }
        }
    }

    fn node_to_resolved(&self, node: &VfsNode) -> ResolvedNode {
        match node {
            VfsNode::StaticDir { .. } => ResolvedNode::Dir,
            VfsNode::DynamicDir { .. } => ResolvedNode::Dir,
            VfsNode::ComputedFile { generator } => ResolvedNode::ComputedFile {
                generator: generator.clone(),
            },
            VfsNode::DevNull => ResolvedNode::DevNull,
            VfsNode::DevStdin => ResolvedNode::DevStdin,
            VfsNode::DevStdout => ResolvedNode::DevStdout,
            VfsNode::DevStderr => ResolvedNode::DevStderr,
            VfsNode::Passthrough { real_path } => ResolvedNode::PassthroughDir {
                real_path: real_path.clone(),
                subpath: String::new(),
            },
            VfsNode::LogFile { buffer_name } => ResolvedNode::LogFile {
                buffer_name: buffer_name.clone(),
            },
            VfsNode::Symlink { target } => ResolvedNode::Symlink {
                target: target.clone(),
            },
        }
    }

    /// Read file content from a virtual path.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        let resolved = self.resolve(path)?;
        match resolved {
            ResolvedNode::ComputedFile { generator } => self.read_computed(&generator),
            ResolvedNode::DevNull => Ok(Vec::new()),
            ResolvedNode::DevStdin | ResolvedNode::DevStdout | ResolvedNode::DevStderr => {
                // In Phase 3, these return empty; actual stdio mapping comes later
                Ok(Vec::new())
            }
            ResolvedNode::LogFile { buffer_name } => {
                if let Some(buffer) = self.log_buffers.get(&buffer_name) {
                    let guard = buffer.read().unwrap_or_else(|p| p.into_inner());
                    Ok(guard.to_jsonl().into_bytes())
                } else {
                    Ok(Vec::new())
                }
            }
            ResolvedNode::PassthroughFile { real_path, subpath } => {
                passthrough::passthrough_read(&real_path, &subpath).map_err(VfsError::IoError)
            }
            ResolvedNode::Dir | ResolvedNode::PassthroughDir { .. } => {
                Err(VfsError::NotAFile(path.to_string()))
            }
            ResolvedNode::Symlink { target } => self.read(&target),
        }
    }

    fn read_computed(&self, generator: &FileGenerator) -> Result<Vec<u8>, VfsError> {
        match generator {
            FileGenerator::ProcStatus(pid) => {
                let table = clank_process::process_table();
                let guard = acquire_process_table_read!(table)?;
                if let Some(entry) = guard.get(clank_process::Pid(*pid)) {
                    Ok(proc_fs::generate_proc_status(entry).into_bytes())
                } else {
                    Err(VfsError::NotFound(format!("/proc/{pid}/status")))
                }
            }
            FileGenerator::ProcCmdline(pid) => {
                let table = clank_process::process_table();
                let guard = acquire_process_table_read!(table)?;
                if let Some(entry) = guard.get(clank_process::Pid(*pid)) {
                    Ok(proc_fs::generate_proc_cmdline(entry))
                } else {
                    Err(VfsError::NotFound(format!("/proc/{pid}/cmdline")))
                }
            }
            FileGenerator::ProcEnviron(_pid) => {
                // In the synthetic model, all processes share the shell's environment.
                // Populate with real env vars but exclude secret variable names.
                let mut env: Vec<(String, String)> = std::env::vars().collect();

                // Filter out any keys that exist in the secret store
                if let Some(auth) = clank_auth::try_auth() {
                    let guard = auth.read().unwrap_or_else(|p| p.into_inner());
                    env.retain(|(k, _)| !guard.secrets.contains_key(k));
                }

                Ok(proc_fs::generate_proc_environ(&env))
            }
            FileGenerator::SystemPrompt => {
                let table = clank_process::process_table();
                let guard = acquire_process_table_read!(table)?;
                let count = guard.list().count();
                Ok(proc_fs::generate_system_prompt(count).into_bytes())
            }
            FileGenerator::BinCommand(name) => {
                // Return help text for the command from ManifestRegistry
                if let Some(reg) = clank_manifest::try_registry() {
                    let guard = reg.read().unwrap_or_else(|p| p.into_inner());
                    if let Some(manifest) = guard.get(name) {
                        return Ok(clank_manifest::generate_help(manifest).into_bytes());
                    }
                }
                Err(VfsError::NotFound(format!("/bin/{name}")))
            }
        }
    }

    /// Write data to a virtual path.
    ///
    /// Only /dev/null (discards) and passthrough paths (real FS) accept writes.
    /// Everything else returns ReadOnlyFilesystem.
    pub fn write(&self, path: &str, data: &[u8]) -> Result<usize, VfsError> {
        match self.resolve(path) {
            Ok(resolved) => match resolved {
                ResolvedNode::DevNull => Ok(data.len()),
                ResolvedNode::PassthroughFile { real_path, subpath }
                | ResolvedNode::PassthroughDir { real_path, subpath } => {
                    passthrough::passthrough_write(&real_path, &subpath, data)
                        .map_err(VfsError::IoError)
                }
                _ => Err(VfsError::ReadOnlyFilesystem(path.to_string())),
            },
            Err(VfsError::NotFound(_)) => {
                // Path doesn't exist yet -- check if it's under a passthrough node.
                // If so, allow the write (creating a new file on the real FS).
                if let Some((real_path, subpath)) = self.find_passthrough_parent(path) {
                    passthrough::passthrough_write(&real_path, &subpath, data)
                        .map_err(VfsError::IoError)
                } else {
                    Err(VfsError::NotFound(path.to_string()))
                }
            }
            Err(e) => Err(e),
        }
    }

    /// Find the nearest passthrough ancestor for a path.
    /// Returns (real_base_path, remaining_subpath) if found.
    fn find_passthrough_parent(&self, path: &str) -> Option<(PathBuf, String)> {
        let normalized = normalize_path(path);
        let components: Vec<&str> = normalized.split('/').filter(|c| !c.is_empty()).collect();
        if components.is_empty() {
            return None;
        }

        // Walk the tree looking for the first Passthrough node
        let mut current = &self.root;
        for (i, component) in components.iter().enumerate() {
            match current {
                VfsNode::StaticDir { children } => {
                    if let Some(child) = children.get(*component) {
                        if let VfsNode::Passthrough { real_path } = child {
                            let subpath = components[i + 1..].join("/");
                            return Some((real_path.clone(), subpath));
                        }
                        current = child;
                    } else {
                        return None;
                    }
                }
                VfsNode::Passthrough { real_path } => {
                    let subpath = components[i..].join("/");
                    return Some((real_path.clone(), subpath));
                }
                _ => return None,
            }
        }
        None
    }

    /// List directory entries at a virtual path.
    pub fn readdir(&self, path: &str) -> Result<Vec<DirEntry>, VfsError> {
        let path = normalize_path(path);
        if path == "/" {
            return self.readdir_root();
        }

        let components: Vec<&str> = path.split('/').filter(|c| !c.is_empty()).collect();
        self.readdir_at(&self.root, &components, &path)
    }

    fn readdir_root(&self) -> Result<Vec<DirEntry>, VfsError> {
        if let VfsNode::StaticDir { children } = &self.root {
            let entries: Vec<DirEntry> = children
                .keys()
                .map(|name| DirEntry {
                    name: name.clone(),
                    is_dir: true,
                })
                .collect();
            Ok(entries)
        } else {
            Err(VfsError::NotADirectory("/".to_string()))
        }
    }

    fn readdir_at(
        &self,
        node: &VfsNode,
        components: &[&str],
        full_path: &str,
    ) -> Result<Vec<DirEntry>, VfsError> {
        if components.is_empty() {
            return self.readdir_node(node, full_path);
        }

        match node {
            VfsNode::StaticDir { children } => {
                let child_name = components[0];
                if let Some(child) = children.get(child_name) {
                    if components.len() == 1 {
                        self.readdir_node(child, full_path)
                    } else {
                        self.readdir_at(child, &components[1..], full_path)
                    }
                } else {
                    Err(VfsError::NotFound(full_path.to_string()))
                }
            }
            VfsNode::DynamicDir { generator } => {
                self.readdir_dynamic(generator, components, full_path)
            }
            VfsNode::Passthrough { real_path } => {
                let subpath: String = components.join("/");
                passthrough::passthrough_readdir(real_path, &subpath).map_err(VfsError::IoError)
            }
            _ => Err(VfsError::NotADirectory(full_path.to_string())),
        }
    }

    fn readdir_node(&self, node: &VfsNode, full_path: &str) -> Result<Vec<DirEntry>, VfsError> {
        match node {
            VfsNode::StaticDir { children } => {
                let entries: Vec<DirEntry> = children
                    .iter()
                    .map(|(name, child)| DirEntry {
                        name: name.clone(),
                        is_dir: matches!(
                            child,
                            VfsNode::StaticDir { .. }
                                | VfsNode::DynamicDir { .. }
                                | VfsNode::Passthrough { .. }
                        ),
                    })
                    .collect();
                Ok(entries)
            }
            VfsNode::DynamicDir { generator } => self.readdir_dynamic(generator, &[], full_path),
            VfsNode::Passthrough { real_path } => {
                passthrough::passthrough_readdir(real_path, "").map_err(VfsError::IoError)
            }
            _ => Err(VfsError::NotADirectory(full_path.to_string())),
        }
    }

    fn readdir_dynamic(
        &self,
        generator: &DirGenerator,
        components: &[&str],
        full_path: &str,
    ) -> Result<Vec<DirEntry>, VfsError> {
        match generator {
            DirGenerator::ProcRoot => {
                if components.is_empty() {
                    let table = clank_process::process_table();
                    let guard = acquire_process_table_read!(table)?;
                    Ok(proc_fs::proc_root_entries(&guard))
                } else {
                    let child_name = components[0];
                    if child_name == "self" {
                        let current = self.current_pid();
                        Ok(proc_fs::proc_pid_entries()).and_then(|_| {
                            let redirected = format!("/proc/{current}");
                            if components.len() == 1 {
                                // readdir /proc/self -> readdir /proc/<current_pid>
                                Ok(proc_fs::proc_pid_entries())
                            } else {
                                Err(VfsError::NotADirectory(format!(
                                    "{redirected}/{}",
                                    components[1..].join("/")
                                )))
                            }
                        })
                    } else if child_name == "clank" {
                        if components.len() == 1 {
                            Ok(vec![DirEntry {
                                name: "system-prompt".to_string(),
                                is_dir: false,
                            }])
                        } else {
                            Err(VfsError::NotADirectory(full_path.to_string()))
                        }
                    } else if child_name.parse::<u32>().is_ok() {
                        if components.len() == 1 {
                            Ok(proc_fs::proc_pid_entries())
                        } else {
                            Err(VfsError::NotADirectory(full_path.to_string()))
                        }
                    } else {
                        Err(VfsError::NotFound(full_path.to_string()))
                    }
                }
            }
            DirGenerator::ProcPid(_pid) => {
                if components.is_empty() {
                    Ok(proc_fs::proc_pid_entries())
                } else {
                    Err(VfsError::NotADirectory(full_path.to_string()))
                }
            }
            DirGenerator::ProcClank => {
                if components.is_empty() {
                    Ok(vec![DirEntry {
                        name: "system-prompt".to_string(),
                        is_dir: false,
                    }])
                } else {
                    Err(VfsError::NotADirectory(full_path.to_string()))
                }
            }
            DirGenerator::BinCommands => {
                if components.is_empty() {
                    // List all registered builtin names from ManifestRegistry
                    if let Some(reg) = clank_manifest::try_registry() {
                        let guard = reg.read().unwrap_or_else(|p| p.into_inner());
                        let entries: Vec<DirEntry> = guard
                            .names()
                            .map(|name| DirEntry {
                                name: name.to_string(),
                                is_dir: false,
                            })
                            .collect();
                        Ok(entries)
                    } else {
                        Ok(Vec::new())
                    }
                } else {
                    // /bin/<name> -- check if the command exists in the registry
                    let cmd_name = components[0];
                    if components.len() == 1
                        && let Some(reg) = clank_manifest::try_registry()
                    {
                        let guard = reg.read().unwrap_or_else(|p| p.into_inner());
                        if guard.contains(cmd_name) {
                            // It's a "file" in /bin/
                            return Err(VfsError::NotADirectory(full_path.to_string()));
                        }
                    }
                    Err(VfsError::NotFound(full_path.to_string()))
                }
            }
        }
    }

    /// Get synthetic metadata for a virtual path.
    pub fn stat(&self, path: &str) -> Result<VfsMetadata, VfsError> {
        let resolved = self.resolve(path)?;
        match resolved {
            ResolvedNode::Dir => Ok(VfsMetadata::synthetic_dir()),
            ResolvedNode::ComputedFile { generator } => {
                let content = self.read_computed(&generator)?;
                Ok(VfsMetadata::synthetic_file(content.len() as u64))
            }
            ResolvedNode::DevNull
            | ResolvedNode::DevStdin
            | ResolvedNode::DevStdout
            | ResolvedNode::DevStderr => Ok(VfsMetadata::synthetic_file(0)),
            ResolvedNode::LogFile { buffer_name } => {
                if let Some(buffer) = self.log_buffers.get(&buffer_name) {
                    let guard = buffer.read().unwrap_or_else(|p| p.into_inner());
                    let size = guard.to_jsonl().len() as u64;
                    Ok(VfsMetadata::synthetic_file(size))
                } else {
                    Ok(VfsMetadata::synthetic_file(0))
                }
            }
            ResolvedNode::PassthroughDir { real_path, subpath }
            | ResolvedNode::PassthroughFile { real_path, subpath } => {
                passthrough::passthrough_stat(&real_path, &subpath).map_err(VfsError::IoError)
            }
            ResolvedNode::Symlink { .. } => Ok(VfsMetadata::synthetic_symlink()),
        }
    }

    /// Check if a path is within the virtual filesystem.
    pub fn is_virtual_path(&self, path: &str) -> bool {
        let normalized = normalize_path(path);
        if normalized == "/" {
            return true;
        }
        let first = normalized.split('/').find(|c| !c.is_empty());
        matches!(
            first,
            Some("bin" | "dev" | "etc" | "home" | "mnt" | "proc" | "tmp" | "usr" | "var")
        )
    }

    /// Push a log event to a named buffer.
    pub fn log_event(&self, buffer_name: &str, event: LogEvent) {
        if let Some(buffer) = self.log_buffers.get(buffer_name) {
            let mut guard = buffer.write().unwrap_or_else(|p| p.into_inner());
            guard.push(event);
        }
    }

    /// Get access to a named log buffer.
    pub fn log_buffer(&self, name: &str) -> Option<Arc<RwLock<LogBuffer>>> {
        self.log_buffers.get(name).cloned()
    }
}

/// A resolved VFS node (the result of path resolution).
#[derive(Debug, Clone)]
pub enum ResolvedNode {
    Dir,
    ComputedFile { generator: FileGenerator },
    DevNull,
    DevStdin,
    DevStdout,
    DevStderr,
    PassthroughDir { real_path: PathBuf, subpath: String },
    PassthroughFile { real_path: PathBuf, subpath: String },
    LogFile { buffer_name: String },
    Symlink { target: String },
}

/// Normalize a path: ensure it starts with /, remove trailing slashes, collapse //.
fn normalize_path(path: &str) -> String {
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };

    let components: Vec<&str> = path.split('/').filter(|c| !c.is_empty()).collect();
    if components.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", components.join("/"))
    }
}
