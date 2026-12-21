# Tauri 个人信息聚合软件计划书

**版本** 1.0 · **日期** 2026 年 11 月 21 日

## 产品目标与首版范围

做一款个人桌面订阅软件。把关注的哔哩哔哩 UP 主、网站 RSS 和带媒体附件的订阅放进同一个收件箱。打开应用就能看到更新，文章可以直接阅读，支持的视频和音频可以直接播放。已读、收藏、稍后看和支持续播的媒体进度都保存在本机。

首版按 **Windows 11 x64、单人使用、纯 JavaScript 前端和 Rust 后端**规划。应用安装后即可使用 RSS、阅读和搜索，订阅记录与阅读状态由本机 SQLite 保存。B 站首版目标是手动添加 UP 主主页链接或 UID，随后自动获取该 UP 主的新投稿。导入 B 站账号现有关注列表作为后续功能，取决于能否取得明确授权的数据接口。

| 版本 | 用户可完成的操作 |
| --- | --- |
| 首版 | 粘贴网页或订阅地址，发现并预览 RSS、Atom、JSON Feed。按文件夹整理订阅，导入和导出 OPML。查看未读、收藏和稍后看，按来源、日期和媒体类型筛选，搜索本机内容。在应用内播放可嵌入的 B 站公开视频、兼容的 MP4 及常见音频附件。备份和恢复本机数据。 |
| 1.1 | 增加标签、保存筛选、关键词规则、可选通知、播放队列和托盘刷新。根据实际订阅源需求验证 HLS 播放及按需提取文章正文。 |
| 后续 | 验证其他桌面系统后逐个发布。根据多设备需求评估同步，再按平台授权范围评估 B 站关注列表导入。 |

## 成熟产品参考

| 参考对象 | 采用的成熟做法 | 本项目的实现 |
| --- | --- | --- |
| NetNewsWire | 未读和今日视图、阅读模式、快捷键、OPML 互通。 | 左栏选择订阅或视图，中栏浏览条目，右栏读文章或打开播放器。键盘可完成切换、标记与收藏。 [NetNewsWire 功能](https://netnewswire.com/) |
| Miniflux、FreshRSS | Miniflux 保存 HTTP 缓存验证信息并按来源安排刷新，FreshRSS 支持独立设置各订阅的刷新频率。 | 一个 Rust 调度器跟踪每个来源的下次刷新时间。按站点限制并发，失败时退避，用户可以单独刷新来源。 [Miniflux 刷新实现](https://github.com/miniflux/v2/blob/main/internal/reader/handler/handler.go) · [FreshRSS 刷新文档](https://freshrss.github.io/FreshRSS/en/users/09_refreshing_feeds.html) |
| Inoreader | 用来源范围和条件触发打标签、稍后看等操作。 | 1.1 先实现本地规则预览和执行记录，用户能看到匹配原因，重复接收同一条目时避免重复执行规则。 [Inoreader Rules](https://www.inoreader.com/features/rules) |
| Pocket Casts | 独立的正在播放视图、播放进度和下一项队列。 | 为能读取播放事件的媒体保存本机进度。1.1 加入队列，离开当前内容时保持播放状态可见。 [Pocket Casts 播放与队列](https://support.pocketcasts.com/knowledge-base/playing-episodes-and-managing-your-queue/) |

## 总体架构与模块边界

使用 **Tauri 2 + Svelte 5 / Vite / JavaScript + Rust / Tokio + SQLite**。按模块组织一个 Rust 后端构建产物，使用 Tauri IPC 连接本地前端。Svelte 组件用 JavaScript 编写，跨前后端的数据结构用 Rust `serde` 和 JS 的 JSDoc 描述，启用 `checkJs` 检查接口调用。SQLite 访问、HTTP 刷新、文件导入与备份集中在 Rust，界面通过业务命令调用。Windows 使用系统 WebView2，后续平台分别实测媒体兼容性。 [Tauri 进程模型](https://v2.tauri.app/concept/process-model/) · [Tauri 前端选型](https://v2.tauri.app/start/frontend/) · [Tauri IPC](https://v2.tauri.app/develop/calling-rust/) · [Tokio](https://tokio.rs/)

```mermaid
flowchart LR
    UI["本地界面 · Svelte / JavaScript"] -->|"业务命令"| IPC["Tauri IPC · 权限与参数检查"]
    IPC --> App["Rust 应用服务"]
    App --> DB[("SQLite · 条目、用户状态、FTS5")]
    App --> Scheduler["调度器 · Tokio"]
    Scheduler --> Adapters["来源适配器 · RSS / Atom / JSON Feed / B站来源"]
    Adapters -->|"请求与解析"| Sources["网站订阅与已配置的投稿来源"]
    Adapters -->|"标准化条目"| App
    App -->|"选择播放方式"| Native["本地媒体 WebView · HTML5 播放"]
    Native -->|"保存当前进度"| IPC
    Native -->|"点击后加载"| Files["媒体附件"]
    App -->|"点击后打开"| Embed["独立 WebView · B 站官方播放器"]
```

| 模块 | 选型与职责 |
| --- | --- |
| 桌面界面 | Svelte 组件按订阅、收件箱、阅读、播放和设置组织。列表使用游标分页，用 TanStack Virtual 按视口渲染条目，保留当前条目和滚动位置。先显示本地数据，刷新完成后只更新受影响的列表和计数。 [TanStack Virtual 的 Svelte 适配器](https://tanstack.com/virtual/latest/docs/framework/svelte/svelte-virtual) |
| 应用服务 | Rust 管理订阅、已读、收藏、播放状态和导入导出。从 `add_subscription`、`list_entries`、`set_read_state`、`refresh_subscription`、`resolve_playback` 等窄接口起步。列表使用 `(排序时间, 条目 ID)` 作为游标。命令返回结构化错误，事件用来提示前端重新查询相关数据。 |
| 来源适配器 | `reqwest` 负责 HTTP，`feed-rs` 解析 RSS、Atom、JSON Feed。统一输出来源标识、条目标识、时间、正文和媒体描述。B 站适配器负责 UP 主 UID、投稿来源配置和 BV 号提取。新增来源时沿用同一入库与去重流程。 [reqwest](https://github.com/seanmonstar/reqwest) · [feed-rs](https://github.com/feed-rs/feed-rs) |
| 刷新调度 | Tokio 执行有界并发任务。数据库记录每个来源的下次刷新时间、上次成功时间及错误状态。一个来源只保留一个刷新任务，手动刷新可加入正在运行的任务。首版在应用运行时刷新，进程退出后暂停，启动或唤醒后补做逾期任务。 |
| 数据与搜索 | 使用 `rusqlite` 随程序打包 SQLite。一个写入队列串行提交事务，列表与搜索走只读连接，数据库工作在专用线程执行。WAL 支持读写并行，FTS5 支持本地检索，备份与恢复由 Rust 管理。 [rusqlite](https://github.com/rusqlite/rusqlite) · [SQLite WAL](https://sqlite.org/wal.html) · [FTS5](https://sqlite.org/fts5.html) |
| 阅读与媒体 | 正文清洗后再显示，默认延迟加载外部图片。媒体按来源选择 HTML5 播放器、B 站官方嵌入或打开原网页。播放器的播放、进度和错误能力通过统一的数据模型描述，界面按能力显示控件。 [Ammonia](https://docs.rs/ammonia/latest/ammonia/) · [B 站外链播放器](https://player.bilibili.com/) |
| 打包与诊断 | 首版交付 Windows NSIS 安装包，提供每个来源的刷新状态和可导出的本机诊断。对外分发时配置 Windows 代码签名，后续启用 Tauri 更新包签名和升级测试。 [Tauri Windows 安装包](https://v2.tauri.app/distribute/windows-installer/) · [Tauri Updater](https://v2.tauri.app/plugin/updater/) |

## 订阅刷新与数据完整性

**订阅。** 粘贴订阅 URL 时直接解析。粘贴网页地址时读取页面声明的订阅链接，列出预览供用户选择。导入 OPML 前预览订阅和文件夹，重复导入可合并。每个来源显示最近成功刷新时间、下次重试时间和错误原因，离线时保留已有条目。 [OPML 2.0](https://opml.org/spec2.opml)

**刷新。** 有缓存验证信息的 RSS 请求带 `If-None-Match` 或 `If-Modified-Since`，收到 `304` 时记录本次检查。收到新内容后，条目变更、搜索索引和新的验证信息在同一事务提交。编辑、暂停或删除订阅时，废弃该来源在途任务的旧结果。网络失败时指数退避加随机抖动，遇到 `429` 时遵守服务端提供的 `Retry-After`。首轮用 30 分钟的缺省刷新间隔、全局 8 个和每站点 2 个并发请求起测，尊重上游的缓存有效期和限流要求。恢复网络后分批补刷。 [HTTP 语义 RFC 9110](https://www.rfc-editor.org/rfc/rfc9110) · [HTTP 429 RFC 6585](https://www.rfc-editor.org/rfc/rfc6585#section-4) · [Miniflux 刷新实现](https://github.com/miniflux/v2/blob/main/internal/reader/handler/handler.go)

**条目与用户状态。** `subscriptions` 存订阅和刷新状态，`entries` 存内容及条目键，`entry_state` 存已读、收藏、稍后看状态，`media_assets` 和 `playback_state` 存媒体描述及续播记录。条目优先按同一订阅下的 GUID 去重，无 GUID 时使用规范 URL，最后才用可复现的内容指纹。B 站投稿用 BV 号标识。若后续支持 B 站续播，多 P 进度按 BV 号及分 P 单独保存。首版保留不同来源的出处，后续可把同一 BV 号的订阅记录折叠展示。更新条目时保留用户状态。

**中文搜索。** SQLite FTS5 用于标题、作者与正文。首版比较真实中文样本文档上的检索效果，三字及以上的中文片段可用 trigram 索引，单字和双字搜索在标题与作者上使用带筛选和分页的短词查询。验收覆盖简体中文、英文缩写、标点和混合查询。 [SQLite FTS5 分词器](https://sqlite.org/fts5.html#the_trigram_tokenizer)

**备份与迁移。** 通过 SQLite Backup API 生成一致性备份。OPML 用于跨阅读器迁移订阅，完整备份用于恢复历史内容及用户状态。应用升级前自动备份并执行版本化迁移，恢复前核验文件完整性、架构版本和剩余磁盘空间。选用已经修复 WAL-reset 问题的 SQLite 版本，打包后核验实际运行版本。 [SQLite Backup API](https://sqlite.org/backup.html) · [SQLite WAL 修复记录](https://sqlite.org/wal.html#the_wal_reset_bug)

## B 站投稿获取与应用内播放

投稿获取与内嵌播放各走独立链路。粘贴一个 BV 视频就能验证播放器，持续获取某位 UP 主的新投稿则需要可用的投稿来源。

| 能力 | 首版方案与边界 |
| --- | --- |
| 获取 UP 主投稿 | 用户粘贴 UP 主主页或 UID。若验证通过，通过可配置的 RSSHub 实例接入投稿订阅。RSSHub 是独立的第三方来源，它的路由可用性直接决定投稿更新能力。网关失败时保留已入库视频、显示来源状态并允许修改来源。 [RSSHub 投稿路由源码](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/bilibili/video.ts) |
| 导入 B 站账号关注列表 | B 站开放平台公开了账号授权和授权用户相关接口。查阅到的官方资料尚未确认个人关注列表读取或订阅任意 UP 主投稿的授权能力。仅在确认有适用接口和权限后排期。首版可批量粘贴目标 UP 主链接。 [B 站开放平台](https://open.bilibili.com/doc/) · [授权用户公开信息接口](https://open.bilibili.com/doc/4/feb66f99-7d87-c206-00e7-d84164cd701c) |
| B 站视频内播 | 从受支持的 B 站视频链接解析 BV 号，用户点击后在独立媒体 WebView 中加载官方播放器。验证普通投稿、多 P、全屏、弹幕和重开应用。平台限制或加载失败时，引导用户打开 B 站原视频。 [B 站外链播放器参数](https://player.bilibili.com/) |
| B 站续播 | 官方页面文档列有起始时间参数 `t`。只有验证可用的播放事件接口后，才承诺自动记录进度。首版可保留稍后看和手动标记已看。 [B 站外链播放器参数](https://player.bilibili.com/) |
| RSS 媒体附件 | 首版用原生 `<video>` / `<audio>` 播放 WebView2 兼容的 MP4、MP3 等附件。按媒体 ID 定期保存位置，并在暂停、切换或正常关闭时刷新进度。HLS 放在 1.1 验证，确认 MSE、编码和跨域请求可用后使用 `hls.js`。站点播放器受限时打开原网页。 [hls.js](https://github.com/video-dev/hls.js) |

## 内容隔离与维护

- **隔离应用与第三方内容。** 本地界面使用 Tauri Capabilities、显式命令权限和 CSP。B 站播放器所在的独立 WebView 禁用业务 IPC。本地 HTML5 媒体界面的 IPC 权限仅限上报播放进度，Rust 校验窗口、播放会话和数值范围。原网页由系统浏览器打开。订阅中的 HTML 经允许列表清洗，媒体元素由程序根据结构化数据创建。支持的播放器按域名与 URL 类型匹配。 [Tauri Capabilities](https://v2.tauri.app/security/capabilities/) · [Tauri CSP](https://v2.tauri.app/security/csp/) · [Ammonia](https://docs.rs/ammonia/latest/ammonia/)
- **限制外部请求影响。** Rust 统一校验 URL、重定向、连接超时和解压后大小。公开订阅请求默认只允许 HTTP(S)，拒绝回环、链路本地和私有网络地址，校验实际连接地址。用户自建的内网订阅服务可在设置中显式启用指定主机。受保护源的凭证使用系统凭据存储，诊断日志隐去凭证和带令牌的链接。
- **发布前检查可维护性。** 前后端锁定依赖并检查安全更新。构建流程执行 Rust 和前端静态检查、集成测试及安装包冒烟测试。诊断包含来源状态、失败原因、耗时与应用版本，默认仅保存在本机。

## 实施顺序与交付物

以一名开发者全职、仅验证 Windows 11 x64 为估算前提，首个可日用版本约 **6–8 周**。B 站来源验证贯穿首轮试用，平台申请及第三方服务等待时间另计。

| 阶段 | 工作量 | 交付与完成条件 |
| --- | --- | --- |
| 0 · 验证关键依赖 | 3–5 个工作日 | 做最小 Tauri 原型。用 3 位目标 UP 主验证投稿来源，用 10 条公开视频验证官方播放器，覆盖普通投稿、多 P 和不可嵌入的反例。记录每项能力的成功条件和失败表现。 |
| 1 · 跑通订阅到阅读 | 7–9 个工作日 | 交付三栏窗口、三类订阅格式、刷新调度、条目列表和阅读视图。重复刷新不产生重复条目，关闭应用并离线重开仍能读已缓存内容。 |
| 2 · 接通视频与整理 | 7–9 个工作日 | 接入已验证的 UP 主投稿源，完成 B 站内播、媒体附件播放、未读、收藏和稍后看。首轮试用开始观察 B 站来源稳定性。 |
| 3 · 完成搜索与备份 | 6–8 个工作日 | 交付中文搜索、OPML 导入导出、完整备份恢复及版本迁移测试。用大数据集测量列表、搜索和刷新表现。 |
| 4 · 打包与试用 | 5–7 个工作日 | 交付 Windows 安装包、简要使用说明和已知兼容范围。在干净的 Windows 环境验证安装、升级、播放失败回退和备份恢复，完成连续 7 天来源观察。 |

阶段 0 优先确定两件事。目标 UP 主是否能通过选定来源持续更新，目标视频是否能在 Windows 发行构建中播放。若投稿源不稳定，先继续交付 RSS 与手动添加 B 站视频的功能，并明确标注 UP 主自动追更仍待验证。若内嵌失败，记录适用范围并保留原站入口。完整首版须有至少一条经连续观察通过的 UP 主自动追更路径。

## 首版验收标准

- **真实使用。** 用实际关注的 UP 主和网站运行 7 天，应用运行期间，在正常网络和上游返回新内容的前提下，下次成功刷新即可看到更新。对照原站记录可见的新投稿、到达时间及缺失原因。已确认可嵌入的样本应能在应用内播放，受限样本可回到对应原页面。
- **数据可靠。** 覆盖重复导入、内容更正、`304`、限流、异常退出、迁移失败和恢复。已读、收藏及受支持媒体的续播进度在重启后保留。通过完整备份恢复到一份全新安装，抽查订阅与状态一致。
- **交互性能。** 以 Windows 11 x64、SSD、16 GB 内存、200 个来源和 5 万条本地条目作为首轮测试基准。离线冷启动到首屏可交互目标为 2 秒内，常用列表首屏查询 P95 小于 250 毫秒，三字及以上搜索 P95 小于 500 毫秒。独立记录启动、查询、渲染与网络耗时，方便定位瓶颈。
- **隔离与可恢复。** 非信任内容无法访问本地文件或调用业务命令。单源故障时其他来源照常刷新。看得到失败原因，也能从订阅设置发起重试或修改来源。
