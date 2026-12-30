## Rust 本地提交检查

- 在下游仓库执行 `git commit` 时，只有暂存区包含 `.rs` 或 `Cargo.toml` 变更才会触发 `pre-commit`。钩子用 `deslop-please` 检查暂存快照中的 Cargo 工作区，包含共享库。未暂存的修改不参与检查。
- 仓库已有 `deslop-allow.txt` 时按暂存的基线过滤存量诊断，新增问题阻断提交。检查不会自动扩充基线。缺少工具或检查失败时，解决后重新提交。
- 新克隆或旧项目用新版 Harness 的 `branch sync` 补装本地钩子。Harness `push` 在单元测试通过后独立复查。
