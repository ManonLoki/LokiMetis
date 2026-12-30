# 已核实的依赖兼容边界

本参考记录截至 2026-11-25 的通用依赖准入反馈，供创建下游和主动更新依赖时复用。它不授权增加数据库、卷扫描或其他产品能力，也不把单一 macOS 下游或隔离沙箱的测试结果当成所有新项目或三平台验证。

## SeaORM 2 的参数化语句与执行器

关系型数据库使用 SeaORM 2.0.4 候选和 Entity 模式。查询用 SeaQuery 构造，优先传借用的构造器。选型与 SQLx 例外见[共用 Rust 技术标准](./technology-standards.md)。官方 [ConnectionTrait](https://docs.rs/sea-orm/2.0.4/sea_orm/trait.ConnectionTrait.html) 和 [连接源码](https://docs.rs/crate/sea-orm/2.0.4/source/src/database/connection.rs) 的入口分为：

| 输入 | 入口 |
|---|---|
| 已拥有的 `Statement`（含 SQL 与绑定值） | `execute_raw`、`query_one_raw`、`query_all_raw` |
| 借用的 `StatementBuilder` | `execute`、`query_one`、`query_all` |

这些泛型方法使 `ConnectionTrait` 不再 dyn-compatible；不要生成旧式 `&dyn ConnectionTrait` 或把 owned Statement 交给新借用入口。执行器已在编译期确定时用泛型；必须在既有连接和事务之间运行时选择时，可使用只借用它们的明确枚举分发。适配不能另开连接、嵌套事务、改变提交/回滚所有权，或通过丢掉绑定值改成字符串拼接。

涉及数据库升级时，以真实执行器覆盖未提交数据可见性、成功提交、取消/失败回滚，以及最高风险的迁移和重试；已有下游测试不替代新项目自己的领域与适配器回归。

## 可选卷枚举依赖的行为变化

whichdisk 不是 Harness 默认依赖。只有批准的宿主能力确有需要时，才评估它的具体平台实现：

- [0.7.0 Linux 实现](https://docs.rs/crate/whichdisk/0.7.0/source/src/linux.rs) 的观察路径依赖 `openat2`，缺少支持时失败关闭；该系统调用要求 Linux 5.6 及以上。不能从 crate 声明的 Rust MSRV 推断内核支持。
- [0.6.0 Windows 实现](https://docs.rs/crate/whichdisk/0.6.0/source/src/windows.rs) 使用 fixed/removable DriveType 过滤；[0.7.0 实现](https://docs.rs/crate/whichdisk/0.7.0/source/src/windows.rs) 的列举依据变为本地存储设备类别，可包含光驱。旧产品若把枚举结果直接视为允许扫描的本地卷，升级会改变实际集合。
- 需要保留原内核或卷集合合同的既有项目可先评估 0.6.0；采用 0.7.0 必须先明确目标内核及卷分类策略，并完成对应宿主回归。不得把某个下游保留 0.6.0 的选择推广为所有产品的永久上界。

## 工具链与验证边界

初始化和构建使用当前项目根清单声明的 MSRV。新 Rust 工作区的下界为 1.100.0，成员继承此值。编译失败时核对实际选用的工具链及依赖声明，再用满足项目下界的稳定工具链复测。

这些约束来自官方 registry/API/源码与真实开发回归。新项目仍须验证自己的直接下界、正常解析、实际消费者和所选平台；未执行的平台编译、安装、GUI E2E、签名或分发继续报告未验证。

## 原生依赖补丁

既有项目因已复现的宿主问题需要暂用补丁时，记录依赖版本及提交或锁定归档摘要、目标、应用顺序、原因与退出条件。先核对源码来源，在独立的临时源码副本校验并应用补丁，记录补丁序列的确定性摘要，保留共享 Cargo 源码缓存。干净应用、构建、最终制品在对应宿主的行为分别记录。通用框架问题向依赖项目反馈，上游修复经同场景核验后移除本地补丁。
