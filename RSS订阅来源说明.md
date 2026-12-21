# 订阅来源说明（RSS 与原生 API）

推荐目录提供 41 个来源：13 个原生 API 预设、21 个原站 RSS（含 10 个 NewsHub 日报与精选），以及 7 个 RSSHub 路由，覆盖 NewsHub 资讯、项目发布、热点榜单、科技资讯、开发社区、AI 与研究、博客与阅读。

## 使用方式

1. 打开「添加订阅」→「推荐来源」。
2. 搜索名称或主题，按分类筛选，选择需要的来源。
3. 检查来源、名称和文件夹；RSSHub 与 NewsNow 来源分别使用各自的实例地址。
4. 点击「添加订阅」确认，随后获取内容。

推荐目录不会自动添加全部来源，也不会修改已有订阅和阅读状态。Hacker News、V2EX 热议、知乎热榜、GitHub Trending 默认点开条目直接打开原网页，可在确认前调整。

## 原生 API

在「手动添加」中可选择「GitHub 项目」「Hacker News」「热榜聚合」，也可以直接选择推荐目录中的预设。这三类不经过 RSSHub。

| 类型 | 预设与输入 | 获取方式 |
| --- | --- | --- |
| GitHub 项目 | Tauri、Svelte 版本发布；也可填写 `owner/repo` 或 GitHub 仓库地址 | 公开 Releases API，最多最近 30 条；包含发布说明，预发布版本会标注 |
| GitHub 项目发现 | 默认 `is:public`，覆盖所有语言的公开项目，不设最低 Stars；可自定义主题等搜索条件 | 官方仓库搜索 API，按 Stars 降序取前 30 个；不等同于 Trending 日榜／周榜 |
| Hacker News | 热门、最新、精选、Ask HN、Show HN、招聘 | 官方 API，取当前榜单前 30 条并获取分数、评论数及讨论链接 |
| NewsNow 热榜 | 知乎热榜、微博热搜、百度热搜、B站热搜 | 独立 NewsNow JSON API，支持公共实例和自建实例 |

GitHub 目前只支持公开仓库、匿名请求，不保存令牌；超过匿名配额时会显示错误并沿用已有内容。项目没有 Releases 时可以正常添加，但版本列表为空。

NewsNow 默认实例为 `https://newsnow.busiyi.world`，来源 ID 分别为 `zhihu`、`weibo`、`baidu`、`bilibili-hot-search`。实例地址支持子路径，不含 `/api/s`、查询参数或片段；访问本地实例时需启用内网选项。NewsNow 与 RSSHub 的实例偏好分别保存在本机，更改偏好只影响后续添加。

选中单个 HN、NewsNow 或 GitHub 项目发现订阅时，当前榜单按 API 排名显示，离榜条目保留在后面；综合收件箱仍按内容时间排序。刷新只更新内容与排名，不重置已读、收藏或稍后看。无发布时间的热榜条目使用首次入库时间，后续刷新不会改成新消息。

**2026 年 11 月 21 日**使用应用自身 Rust 网络层验证：GitHub Releases 30 条、项目搜索 30 条、HN 热门 30 条、知乎 20 条、微博／百度／B站各 30 条。结果只代表当次可用性；NewsNow 公共服务可能提供缓存榜单或暂时不可用。

OPML 导出包含 `muduKind`、`muduLinkOnly` 扩展属性，在本应用重新导入时保留 API 来源类型与原网页阅读模式。其他阅读器可能不识别这些扩展。

### 开发验证

- 后端单测：`cargo test --manifest-path src-tauri/Cargo.toml --lib`。
- 真实 API 联通：`cargo test --manifest-path src-tauri/Cargo.toml --lib adapter_tests::live_ -- --ignored --nocapture --test-threads=1`。这些测试默认跳过，显式运行会消耗公开 API 配额。
- 表单回归：`node --conditions=browser --test scripts/source-dialog.test.mjs`。需要 `jsdom`；沿用其他界面测试的 `TRANSLATION_TEST_DEPS` 外部依赖目录约定。

## 原站 RSS

### NewsHub：五个主题的日报与精选

2026 年 12 月 2 日对照站方 [接入文档](https://wqu.guru/agent)、[OpenAPI](https://wqu.guru/openapi.yaml)、[内容处理说明](https://wqu.guru/about/how-it-works) 与 [公开信源目录](https://wqu.guru/api/public/sources) 接入。信源目录当次返回 261 项，包含原站 RSS、GitHub Releases Atom、官方更新日志、JSON 接口、YouTube Feed、X 列表、网页与 sitemap 等；这是聚合源条目数，不等于独立账号数。站方说明其流程是抓取、模型中文化与摘要、评分、事件合并，再生成日报。Ship 表示开发依赖与版本变更，只收官方一手来源。

「添加订阅」→「推荐来源」→「NewsHub 资讯」中提供以下 10 个预设。添加时按主题保存到 AI 与研究、投资、商业、开发依赖、创作者合作文件夹：

| 主题 | 日报 RSS | 精选 RSS |
| --- | --- | --- |
| 开发依赖 Ship | `https://wqu.guru/feed/daily.xml?topic=ship` | `https://wqu.guru/feed.xml?topic=ship` |
| AI | `https://wqu.guru/feed/daily.xml` | `https://wqu.guru/feed.xml` |
| 投资 Invest | `https://wqu.guru/feed/daily.xml?topic=invest` | `https://wqu.guru/feed.xml?topic=invest` |
| 商业 Biz | `https://wqu.guru/feed/daily.xml?topic=biz` | `https://wqu.guru/feed.xml?topic=biz` |
| 创作者合作 Collab | `https://wqu.guru/feed/daily.xml?topic=collab` | `https://wqu.guru/feed.xml?topic=collab` |

- 无需账号、密钥、RSSHub 或本地模型。中文摘要与筛选由 NewsHub 提供，应用按现有 RSS 流程同步。
- 日报最多最近 30 期，每期一条。RSS 只提供标题和导语，**不含完整日报各个栏目**；预设默认打开完整日报网页。取消「点开条目直接打开原网页」后可在阅读器内查看导语。
- 精选最多最近 50 条，可能少于 50 条；包含中文摘要、来源名称与原文链接，预设默认站内阅读。文章完整内容仍需打开 NewsHub 条目或原文。
- 直接粘贴 `https://wqu.guru/newshub/daily?topic=ship` 或具体日期的日报页，自动保存为对应主题的日报 RSS；资讯页自动保存为精选，`sort=live` 对应全部动态。自动转换前校验主题，避免网页里的通用 RSS 链接把 Ship 误订成 AI。
- 支持直接添加 `/feed/all.xml?topic=ship` 读取全部动态，或通过 `source`、`tag` 订阅单一信源或话题；页面和 RSS 的参数顺序会归一，避免重复订阅。`crypto` 兼容为 `invest`。RSS 不支持的 `category`、`q` 等筛选会明确提示，不会静默丢掉条件。
- 请求使用应用已有 User-Agent、网络代理、大小限制与错误退避；保留 GUID 去重、已读/收藏状态和 OPML 导入导出。网页可能出现 Cloudflare 验证，公开 RSS 当次可直接读取。
- 公开 REST API 还提供 `/api/public/items`、`/api/public/sources`、`/api/public/dailies`、`/api/public/daily/{date}`、事件和统计等能力。本次阅读订阅使用 RSS；未新增站方的采集后台、模型评分或每日生成服务。

开发验证：`cargo test --manifest-path src-tauri/Cargo.toml --lib adapter_tests::live_newshub_topics -- --ignored --nocapture --test-threads=1`，使用应用 Rust 网络层串行核验 10 个预设。普通后端单测覆盖主题保留、页面/RSS 归一、过滤条件、原文链接与 OPML；表单回归覆盖日报与精选不同的阅读模式。

2026 年 12 月 2 日真实请求结果：五个主题的日报各 30 期；精选 Ship 15 条、AI 50 条、Invest 50 条、Biz 23 条、Collab 50 条，10 个入口全部通过应用网络层获取并解析。条数随上游更新变化。

### 其他原站 RSS

以下地址于 **2026 年 11 月 21 日**核验，均返回 HTTP 200 且包含订阅条目。这是当次请求结果，不代表持续可用性保证。

| 来源 | 分类 | 订阅地址 |
| --- | --- | --- |
| 橘鸦 AI 早报 | AI 与研究 | `https://daily.juya.uk/rss.xml` |
| IT之家 | 科技资讯 | `https://www.ithome.com/rss/` |
| Solidot | 科技资讯 | `https://www.solidot.org/index.rss` |
| 少数派 | 博客与阅读 | `https://sspai.com/feed` |
| 阮一峰的网络日志 | 博客与阅读 | `https://www.ruanyifeng.com/blog/atom.xml` |
| Hacker News | 开发社区 | `https://news.ycombinator.com/rss` |
| GitHub 官方博客 | 开发社区 | `https://github.blog/feed/` |
| Cloudflare 博客 | 开发社区 | `https://blog.cloudflare.com/rss/` |
| Hugging Face 博客 | AI 与研究 | `https://huggingface.co/blog/feed.xml` |
| OpenAI 官方动态 | AI 与研究 | `https://openai.com/news/rss.xml` |
| Simon Willison | AI 与研究 | `https://simonwillison.net/atom/everything/` |

### 橘鸦 AI 早报与 B 站展示页

`https://www.bilibili.com/toy/juya-ai-daily/index.html` 是日报的 B 站展示页，不是专属订阅协议。作者原站为 `https://daily.juya.uk/`，已提供标准全文 RSS。

- 推荐目录预设保留用户熟悉的 B 站地址；也可以直接在「网站 / RSS」粘贴该地址，应用会精确识别并保存作者 Feed 地址。
- B 站内层 Toy 页面、作者首页和每期 `/issues/YYYY-MM-DD/` 页面也会解析为同一个订阅地址，避免因展示地址不同重复订阅。
- 默认站内阅读，保留全文、配图、出处以及 B 站／YouTube 视频版链接；整期日报仍归为文章。
- 2026 年 11 月 21 日使用应用 Rust 网络层验证，Feed 包含最近 10 期（11 月 12 日至 21 日）。首次同步这 10 期，后续按正常订阅刷新追更，不自动补齐全部历史。
- 无需登录、Cookie 或 RSSHub 实例。继续沿用现有的正文清理、稳定 GUID 去重与条件请求。

## RSSHub 来源

以下路由于 **2026 年 11 月 21 日**对照 RSSHub 官方源码核验。路由存在不代表某个实例一定可用：还取决于实例配置、网络、限流和上游网站。当次访问公共实例 `https://rsshub.app` 的 V2EX 热议和 Hugging Face 每日论文均返回 HTTP 403。

| 来源 | 分类 | 路由 | 条件或限制 |
| --- | --- | --- | --- |
| V2EX 热议 | 开发社区 | `/v2ex/topics/hot` | 官方路由声明无需额外配置 |
| 掘金每周热门 | 开发社区 | `/juejin/trending/all/weekly` | 官方路由声明无需额外配置 |
| Hugging Face 每日论文 | AI 与研究 | `/huggingface/daily-papers/date/0` | 官方路由声明无需额外配置；末尾数字为最低票数 |
| 少数派 Matrix | 博客与阅读 | `/sspai/matrix` | 官方路由声明无需额外配置 |
| 36氪快讯 | 科技资讯 | `/36kr/newsflashes` | 依赖网页解析，可能受原站改版或反爬影响 |
| 知乎热榜 | 科技资讯 | `/zhihu/hot` | 官方标记存在反爬；实例可选配置 `ZHIHU_COOKIES`，仍可能失败 |
| GitHub Trending | 开发社区 | `/github/trending/daily/any` | 必须在 RSSHub 服务器设置 `GITHUB_ACCESS_TOKEN`，不要把令牌填入路由或实例地址 |

### 手动添加与实例地址

选择「添加订阅」→「手动添加」→「RSSHub」，分别填写实例根地址和以 `/` 开头的路由。例如实例 `https://rss.example.com` 配合 `/v2ex/topics/hot`。

- 实例地址支持服务子路径，例如 `https://example.com/rsshub`；不能包含查询参数或 `#` 片段。
- 路由可以包含查询参数，例如 `/v2ex/topics/hot?limit=10`；不要在路由里填写完整网址。
- 本地或私网实例需勾选「允许连接本地或内网订阅服务」。
- 已有完整订阅网址时，也可在「网站 / RSS」中直接添加。
- 应用目前仅将使用过的 RSSHub 实例地址保存在本机；修改该地址只影响后续添加，已有订阅不会自动迁移到新实例。

### 官方路由源码

- [V2EX 热议](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/v2ex/topics.ts)
- [掘金热门](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/juejin/trending.ts)
- [Hugging Face 每日论文](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/huggingface/daily-papers.ts)
- [少数派 Matrix](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/sspai/matrix.ts)
- [36氪快讯](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/36kr/index.ts)
- [知乎热榜](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/zhihu/hot.ts)
- [GitHub Trending](https://github.com/DIYgod/RSSHub/blob/master/lib/routes/github/trending.tsx)

推荐目录的数据位于 `src/lib/sources.js`，新增或调整推荐来源时应同步更新此说明。

## 侧边栏 B站涨粉榜

侧边栏「全部内容」下方新增「B站涨粉榜」，使用 ZeroRoku（06 数据观测站）的 JSON 接口，独立于 RSS 订阅和阅读状态。支持近 1 日、近 7 日涨粉榜，每榜最多 50 位，展示排名、昵称、UID、当前粉丝、涨粉数和涨粉率；可按昵称/UID 搜索并打开 B 站主页。

- 日榜：`https://zeroroku.com/api/bilibili/fans-trend?period=1&direction=up`。
- 周榜：`https://zeroroku.com/api/bilibili/fans-trend?period=7&direction=up`。
- 数据为该站收录账号的统计，存在采样范围和采集延迟；获取时间是本机取数时间，不是上游统计截止时间。涨粉率按 `delta / (fans - delta)` 计算，分母非正时显示破折号。
- 通过 Rust 网络层请求固定 HTTPS 地址，无需登录或密钥；沿用代理、响应上限与网络地址校验。缓存 60 秒，重复刷新不会密集请求。请求失败时显示错误，并保留当前周期已获取的数据。UID 使用字符串，避免大整数精度丢失。
- 侧边栏不再显示「主题空间」分类导航，主题/来源筛选继续在右侧资讯区使用。
- 2026 年 12 月 2 日应用网络层实测：日榜、周榜各 50 条。测试：`node --conditions=browser --test scripts/bilibili-rank.test.mjs`；联网检查：`cargo test --manifest-path src-tauri/Cargo.toml --lib bilibili_rank::tests::live_bilibili_growth_rankings -- --ignored --nocapture`。

接口源码：[ZeroRoku fans-trend](https://github.com/Jannchie/zeroroku/blob/main/server/api/bilibili/fans-trend.get.ts)。

涨粉榜的 `face` 字段提供 B 站 CDN 头像地址，后端保留并归一为 HTTPS，前端在昵称左侧显示圆形头像；图片请求不携带页面 Referer。头像缺失或加载失败时显示昵称首字，列表内容与排名保持可用。2026 年 12 月 2 日抽查：日榜 50 条均有头像地址，首张头像返回 HTTP 200、image/jpeg。


## 2026-12-02 现有订阅整理

实际订阅加入 NewsHub 五条主题精选（AI、投资、商业、开发依赖、创作者合作），默认站内阅读中文摘要并保留原文链接。日报继续在推荐目录中按需添加，避免默认产生重复内容。

现有量子位和雷锋网归入「AI 与研究」；华尔街见闻及央视／中新网财经归入「投资」；Product Hunt 与钛媒体归入「商业」；科技类原站归入「科技资讯」。原有 GitHub 榜单、LINUX DO、博客与综合新闻保留。去掉来源名称中重复的「新闻资讯 ·」前缀。调整只涉及来源配置，不删除文章或修改已读、收藏、稍后看状态。
