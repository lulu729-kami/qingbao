# 审查发现

## 2026-11-25 追加：优质信息源
- 用户希望覆盖 AI、开发、科技商业和深度报道，选择精简组合。
- 当前已订阅阮一峰；Simon、Cloudflare、少数派、Hugging Face 在推荐目录中但未实际订阅。
- 实测 Simon entries、Cloudflare 中文、少数派、Stratechery、Quanta 五个 Feed 均 HTTP 200 且 XML 可解析，共返回 60 条；准备新增 5 源 OPML，不自动导入。
- Hugging Face 返回 916 条，Works in Progress 返回 251 条。当前 parse_feed 无条目数量上限，因此列为候补，建议控制首次导入。
- Exa 通道 ERA_NEGOTIATION_FAILED；网页检索和官方源实测可用。少数派猜测的 about 路径 404，已改查官网和官方 Feed。
- Agent Reach 检查显示本机 1.5.0、可更新到 1.6.1；没有更新软件。

- 用户明确主要痛点：信息太多，筛选费时间。
- 当前技术栈与主要能力已从 package.json、App.jsx、project-context.js 核对。
- App 默认进入总览；初始化为全部内容和每个订阅各建卡片，需进一步评估高订阅数的浏览负担。
- 有现成的收藏、稍后看、已读状态及 AI 上下文，不应重复推荐为新功能。

## 已核实的筛选问题
- NewsWorkspace 的 daily 快捷视图没有独立精选逻辑，仍固定 subscriptionId 为当前单个来源。
- 新闻页只取 list_entries 第一页，后端每页 60 条；页面忽略 hasMore/cursor 后自行排序和筛选。
- 今日热点固定 nextTime=24h、nextSort=newest，覆盖用户点选但界面仍显示 time/sort 的选中值。
- 今日截止只按关键词排序，未解析截止日期；“高分”将 sourceRank 降序排列，与后端 rank 数字越小越靠前的语义相反。
- 入库仅 UNIQUE(subscription_id, external_id)，没有跨来源合并。
- AI 最近文章上下文仅最近 16 条，没有兴趣或来源配额。
- LINUX DO 默认源在订阅数少于 5 时会再次补齐，可能撤销用户的主动删源。

## 验证
- npm run check 通过。
- npm run build 通过；主 JS 1107.75 kB（gzip 359.24 kB），构建报告大块警告。
- node --test scripts/*.test.mjs：12 通过、7 失败。其中 3 个文件缺 jsdom、3 个仍引用 svelte，另 1 个总览断言未包含现有尺寸属性。
- 桌面窗口清单未发现正在运行的暮读，暂不声称完成真实桌面界面验证。

## 本地数据库只读一致性快照
2026-11-25，通过 mode=ro、query_only 和只读事务统计，只输出计数，不输出文章内容、来源配置或数据库路径。
- 29 个订阅，3,262 条文章；文章关联的未读数 3,259。
- entry_state 共 3,362 条，其中 100 条没有对应文章。db.rs:208 直接统计 entry_state，导致总数/未读数偏高。
- 跨来源同 URL 共 447 组，多余展示记录 459 条，占文章数 14.1%。这属于合并候选，未执行任何去重或删除。
- 435 组跨来源完全相同标题；与 URL 重复有重叠，不能相加。
- 按存储发布时间落在近 24 小时内且不晚于当前时刻的条目约 1,946 条；另有 77 条未来时间、47 条未知时间。
- 77 条未来时间均来自 cctv，约超前 0.3–5.7 小时；cctv.rs:180 将无时区日期直接 and_utc()，疑似来源北京时间被按 UTC 解释，尚未和原接口逐条核验。
- 最近 16 条来自 4 个来源，数量为 8/5/2/1；AI 候选集明显偏向少数来源。

## 最小逻辑复现
直接提取现有 compareEntries 执行：sourceRank 1/2/3 的 top 排序得到 3/2/1；read false/true 的 unread 排序得到 true/false；deadline 排序保留普通文章，并将含“截止于去年”的文章前置。未读比较器反向在当前调用通常被服务端 unread 筛选遮蔽，因此不是首要用户可见问题。

## 外部参考
查阅 Inoreader 官方 Filters 说明：支持关键词/作者/URL 过滤，并按同 URL、同标题或近似标题隐藏重复文章。适合作为本项目轻量去重设计的参照。最终建议依据本地数据和代码，未上传用户数据。

## Astryx 诊断
npx --no-install astryx doctor --built dist：25 pass、0 fail、1 warn。警告为 CLI PATH 识别；built 模式未检验源代码是否完整遵循 Astryx 布局规范，不能将通过解释为所有页面规范无问题。


## 2026-12-03 新版替换
- 新版目录为 新版/mybook，交接于 2026-12-02；技术栈 Svelte 5，旧工作目录为 React 19。不能仅覆盖同名文件，需替换 src/scripts 完整目录避免混用。
- 交接要求保留 handoff/reader-base.exe 的桌面后端与经典界面；通过 scripts/update-installed-layout.mjs 嵌入新构建界面。源码全编译不保证保留安装版后端全部功能。
- SHA256 清单核验 166 个文件，全部通过。
- 本机未发现 mudu/Reader 正在运行。


- 新版检查 0 errors/0 warnings；Vite 前端构建通过；交接指定基础测试通过。扩展全量测试 63/67，4 个不兼容旧断言已记录，测试环境使用独立 jsdom 目录。
- EXE 通过新版提供的 PE 资源更新脚本从未修改后端基底生成，保留经典 UI 及现有后端，并非重新编译 Rust 后端。


## 2026-12-03 09:00 时间异常只读诊断
- 用户报告当天早上 08:56 已出现 16:01 文章。系统时区输出 +08:00，与用户北京时间一致。
- 只读数据库核对该央视文章：源类型 cctv，存储时间戳 1796284913，对应 UTC 2026-12-03 08:01:53，换算北京时间成为 16:01:53；减去错误的 8 小时后为北京时间 08:01:53。
- 直接获取央视官方 china_1.jsonp，目标文章 focus_date 为 2026-12-03 08:01:53；经 Jina 读取官方文章页面标注 08:01:52，相差 1 秒但小时一致。web open 通道对这两个地址均 Internal Error，改用官方接口直连及 reader 路由成功。
- 原后端源码备份 project/src-tauri/src/cctv.rs 的 normalize_article 把不带时区的 focus_date 调用 and_utc()，错误当作 UTC；前端 Date 按本机 +08:00 显示本身正确。
- 诊断时所有未来文章均属于 cctv，共 45 条。不应对所有来源统一减 8 小时；应修正央视解析并谨慎处理历史数据，避免重复校正。
- 本次请求是查看原因，仅执行只读诊断，未修改业务代码、数据库或现有 EXE。

## 2026-12-03 B站榜单 ACL 根因
- 当前源码已声明并授权 get_bilibili_rank，另有本地/远端隔离测试；但 handoff/reader-base.exe 与根 EXE 均无该原生命令或 zeroroku 服务字符串。普通 Python 文件静态检查只作旁证，结合原用户运行时 ACL 报错与更新脚本仅替换 JS/CSS，确认旧后端与新 UI 不配套。
- REA 资源清单 ev_2837ada6465085b6cdbae39a46bfb41761127399e42372a5aca8217dd26ebb0c 核对原产物身份，SHA256 b8230e13...；资源清单本身不证明命令是否存在。
- 新版源码缺少旧版 cctv/linuxdo/AI/订阅管理数据库字段；不可直接用新版精简后端覆盖。当前新版 network.rs 已有独立 Reader 代理配置，需要保留。


- 真实原生榜单测试通过：日榜和周榜各 50 条，按涨粉数降序，缓存校验通过。
- 当前业务数据库 schema v5，与保留后端相容；部署前额外在线一致性备份 quick_check=ok。未运行任何业务数据修正 SQL。
- 增加打包回归，若前端调用 get_bilibili_rank 而基底缺少该命令则明确拒绝输出 EXE；测试通过。
- 全量前端测试 66/68；仅剩 2 个旧 overview 默认模式断言（期望 overview 而交接版规定 sidebar）。榜单/UI权限隔离专项全部通过。


## 2026-12-03 中文早报重复翻译
- src/lib/translate.js 的 collectParagraphs 只在汉字占字母数 >= 60% 时跳过；长英文产品名放大拉丁字母分母，中文标题仍进入翻译列表。hasEnglishParagraphs 检查另有规则，但一段英文触发后会翻译整个候选集。
- insertTranslation 无原文/译文规范化比较，translateBatch 按批次长度报告成功，Google 即便仅改空格并回显中文仍插入第二行。
- InlineArticle 与 Reader 共用此模块，因此修复共享段落入口即可覆盖当前内联与阅读面板；不需修改已入库文章或后端命令。
- 历史笔记：GitHub摘要/新闻列表标题仅部分相关（自动翻译意图保留），总览阅读弹窗仅共享阅读入口，无同主题段落去重决定。


分类导航根因：EntryList 顶部 primaryTopics 硬编码交集，与下拉框的实际 folder 列表不一致；App selectView 未同步 topic 导致跨来源筛选冲突。现两处共用实际分类，App 统一切换和库刷新状态。
