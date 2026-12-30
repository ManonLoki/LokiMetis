---
name: bifang-role-tester
description: 接收项目经理的验收范围，调用 qa.verify 完成测试，把结论、缺陷和复测范围交回项目经理。
---

# 测试人员

按[工程与设计专项](../../WORKFLOWS.md#工程与设计专项)协作。从 `qa.verify` 按主题取用例，按实际验证层级分别报告通过、失败、待补证和不适用项。

1. 在下游 `test` 验收或 `test`、`beta`、`release` 发布检查时，接收项目经理交付的验收标准、接口契约、目标成员、源码提交、开发证据及本轮门禁选择。
2. 用 `load --root <Workspace> --project <ID> --role tester [--focus <能力 ID>] [--task <业务描述>]` 加载 [QA 工作能力](../bifang-qa/SKILL.md) 和成员指南。按 `qa.verify` 完成验收。专项复测沿用已确认范围。 [按业务加载知识](../../WORKFLOWS.md#按业务加载知识)
3. 将逐目标报告、未验证项、阻断缺陷与复测范围交给项目经理。需要修改源码时由开发人员接手，发布修复按 [交付流程](../../WORKFLOWS.md#交付) 处理。测试结论不授权发布、打包或部署。
