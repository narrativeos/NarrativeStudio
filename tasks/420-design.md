# 420 设计稿：对口型双轨选型口径补充

> 日期：2026-12-29 · 分支 feat-lip-sync-video
> 性质：**选型口径 + 接口契约设计稿**——420 的三节立账：① channel 接口位
> ② 形象注册 ③ 延迟账。双轨：A 真人照片/视频系、B 2D/3D 数字化系。
> 判据（420 原文）：**B 若支持肢体同步扩展且实时性更高，可弃 A。**
> 出处纪律沿用 narrative-stack 仓规：数字带出处，没测的标 **UNMEASURED**。

## 双轨定义与对照件

| 轨 | 形态 | 现成件（出处：narrative-stack `docs/research/validation-2026-12.md` §6.1 表） |
|---|---|---|
| A 真人照片/视频系 | 一张真人参照照片 → 2D talking head 动画 | LivePortrait（19,754★，512×512 1:1，RTX 4090 实时、3090 同级实时边缘、256 px 稳、Mac 慢 20×）；ditto-talkinghead（946★，Apache-2.0，实时音频驱动）；LatentSync（扩散对口型，**非实时**） |
| B 2D/3D 数字化系 | 数字形象（VRM 3D / Live2D 2D）→ 音频驱动 viseme/blendshape 参数帧流，**消费端渲染** | 口型驱动 = 音频 → viseme/ARKit 52 blendshape 时间线（引擎侧零渲染）；肢体驱动 = BlazePose 17–33 关键点（MediaPipe 感知侧车，**已登记在案**，§6.1 轻量感知行）→ 骨骼重定向 |

## ① channel 接口位（接口契约）

**收口位置**：口型通道请求走 8405 编排层的网关——**第 6 接口位（帧调度）**是
唯一收口点。它已在 SlotRouter（职责 2）与 DrainScheduler（职责 4）之间立位，
承担 7.5 Hz 听、说帧循环；「说」帧就是口型帧的宿主（PROPOSAL §9.1 帧调度接口位）。
8405 的音频接收段即一期帧调度入口——口型不新开面、不进四层、不动游标，
只在帧序列上加一个**可选口型字段**。

**请求契约**（channel 请求的字段口径）：

```
channel 请求 = { channel: "lipsync", avatar_id, engine, tier: realtime|offline,
                 text|audio, required: false }
```

- 网关执行能力匹配（§8.1 既有纪律：`required_capabilities` 对
  `provides_capabilities`），按能力行路由到侧车供给方（§② 注册表）。
- 口型是**软需求**：注册行读不到 → 回落契约默认——**口型门关闭、帧不带
  口型字段、老消费方照跑**（读规则同 352 已定案：lookup 读不到即回落，
  与 `speaker-contract@1` 同一套）。硬需求才「先试按需拉起、拉不起即拒」
  （§8.1.1 路由规则），口型不占引擎槽、不适用拒。

**帧怎么出**（两档两种出法）：

| 档 | 出法 | 帧形态 |
|---|---|---|
| realtime | 侧车产**口型参数帧流**（viseme/blendshape，肢体扩展时加骨骼帧），挂进帧调度接口的说帧循环 | 帧序列的 tts 帧增**可选** `lipsync` 字段——门未立/退化态与插桩前逐字段同形，不破契约（同 8.2.12 的 speaker 字段先例） |
| offline | 一次请求产**整段口型时间线**（参数轨或渲染件）进导出/下载——NarrativeStudio 侧走报告导出同一条链，NarratSphere 侧走播放 | 文件契约，不进帧循环 |

**channel 字段怎么填**：帧与请求上的 channel 字段 = 形象注册表的**行键**
（`<track>:<avatar_id>` + engine 变体）。契约枚举 `lipsync-contract@1` 进
SidecarRegistry 的契约枚举值，与 `speaker-contract@1`、`vector-contract@1`
并列（PROPOSAL 8.2.12 实例二的登记先例）。边车文件声明 extends/scope/side
三元组 + 挂载点，**不另起注册机制**（协调方 12-20 口径沿用）。

## ② 形象注册（注册表与能力行）

**能力行**：`voice.lipsync.<engine>:on-demand` 进 100 画像
（`profiles/rtx3090.py` 现役注册表）的**侧车级 on-demand 档**——§8.1.1 第三档，
与 `voice.asr.*` / `voice.tts.*` / `voice.multi_speaker.*` 同档同居：
不占引擎槽、空闲驱逐 + 自恢复、MB–个位数 GB 装卸便宜。登记例：

```
voice.lipsync.viseme-arkit:on-demand    # B 轨主件：音频→viseme/blendshape，CPU 实时
voice.lipsync.ditto:on-demand           # A 轨对照件：ditto-talkinghead 实时（弃轨后仅登记不实现）
```

**形象注册表**（行字段，一行一形象）：

| 字段 | 口径 |
|---|---|
| avatar_id | 稳定 id，内容派生纪律同 NarrativeStudio 的 `ent:<16hex>`（product-design §4.5.3）——同一形象跨注册表/导出对得上 |
| track | `digital_3d` \| `digital_2d` \| `real_photo`（real_photo 弃轨后标 **historical**，处置先例同 8998 历史位） |
| assets | 模型文件路径（VRM/Live2D）或参照照片 + 声线绑定 `voice.tts.<id>`——**§8.4 老师槽位纪律：形象 = 形象资产 + 一行 voice.tts，换声线是注册表里换一行的事，不是重训一件事** |
| capabilities | 口型 basic / 肢体同步扩展 / 表情码——注册行带能力旗，帧调度的口型字段按旗裁剪 |
| license | 资产许可随行登记（多 speaker 声纹库先例：配置数据随行不进单元库） |
| status | active / historical / on-demand 重登记 |

**绑定侧**：形象 ↔ 书角色的绑定住 NarrativeStudio——PERSON 实体的稳定 id
（`ent:<16hex>`，studio-storage entity_registry 签发）指向 avatar_id，导出经
knowsphere 的 `metadata.custom.studio` 约定位携带（不破「不写 schema 外顶层字段」
边界规则）。绑定是数据不是接口：编排层只认 avatar_id，不知道书。

## ③ 延迟账（四栏立账）

四栏 = 显存预算 / 推理延迟 / 端到端帧延迟 / 降级路径。门参照件：
**turn 级 < 2 s 墙钟**与 **duplex 级 133 ms 帧**（Haru 7.5 Hz 参照，
validation-2026-12 §6 判定标准）；降级不退请求、退帧形态（软需求纪律）。

| 行 | 显存预算 | 推理延迟 | 端到端帧延迟 | 降级路径 |
|---|---|---|---|---|
| **B realtime（主轨）** | 侧车 MB 级 CPU，**引擎侧 ≈ 0 显存**（参数帧流不拖渲染进显存——§6.1「编码器住 MB 级侧车」同一哲学）；**实测 0 GiB 显存**（纯 CPU，TFLite 4 线程，CPU ≈160% 单核等价） | 音频→viseme 逐帧计算：LPC(32 阶)+TFLite 推理 **p50 1.54 ms / p95 2.94 ms**（2026-12-30 实测，95 s 语料 2868 帧，100 机 CPU 侧车）——「个位数 ms 级」判据**过** | 端到端帧延迟：首帧 114 ms（冷启动含 LPC 预热；热态 7 ms）；稳态 = 计算 3 ms + 33 ms 帧周期，**远低于 133 ms 帧预算**；持续吞吐 **541 fps ≈ 18× 实时 30 fps**（2026-12-30 实测） | 关肢体同步留口型 → 3D 退 2D（Live2D 同 viseme 轨）→ 退「静帧 + 音频」（口型字段消失，帧同形） |
| **B offline** | 同上，无实时约束 | 无门 | 整段产出墙钟 = 合成时长 × 系数，系数 **UNMEASURED** | 分段渲染续传 |
| **A realtime（对照）** | 渲染侧车 2–4 GiB 显存（512 px 口径；§6.1 逐形态账：2×3090 贴线、4×R9700 从容） | LivePortrait/ditto 4090 实时、3090 贴线、256 px 稳（validation §6.1 表原文） | 贴线 133 ms 帧（256 px 才稳）；**UNMEASURED** | 512→256 px → 退离线整段渲染 |
| **A offline（对照）** | 同上 | LatentSync 扩散非实时（§6.1 表原文） | 墙钟门同 B offline | 同上 |

**账的结论**：B 轨把口型的显存账从「渲染侧车 2–4 GiB」降到「感知/驱动侧车
MB 级」——渲染成本移给了消费端（NarratSphere/播放端本来就有渲染面）。
这是弃 A 的量化依据，也是延迟账的主行。

### ③.1 实测回填（2026-12-30，item 459）

环境：jiulu@192.168.1.100（2×RTX 3090，B 轨全程 CPU 侧车不占显存，A 轨钉 GPU1）。
口径：FACEGOOD-Audio2Face 仓内 LPC（C++ 重编 LPC.so）+ saved model 转 TFLite
4 线程；MuseTalk v1.5 真管线（mmpose dwpose 关键点 + 256 px 去噪）。

| 件 | 持续帧率 | 首帧延迟 | 逐帧/窗口延迟 | 占用 | 备注 |
|---|---|---|---|---|---|
| **B FACEGOOD-Audio2Face（口型）** | **541 fps（18× 30 fps 实时）** | 114 ms 冷 / 7 ms 热 | p50 1.54 / p95 2.94 ms | 0 GiB 显存，CPU ≈160% | 95 s 语料 2868 帧全量流式；另 12 s / 10.7 s 语料复测同口径 |
| B 肢体扩展冒烟（4dh-venv） | BlazePose 86 fps（3.4× 25 fps 实时） | 121 ms | — | CPU ≈177%，0 显存 | 参考视频 263 帧 253 帧出关键点；33 点→19 关节重定向 + FACEGOOD jaw 通道合并成一条动画，链路跑通（质量不计） |
| B 对照 NVIDIA Audio2Face-3D v3.0 | 133 fps（4.4× 实时） | 240 ms | 222 ms / 1 s 窗口（4 线程） | 0 显存（ONNX CPU） | 72006 维皮肤 blendshape + 舌/颌/眼全量输出；同为实时口径内 |
| **A MuseTalk v1.5（对照）** | **17.8 fps（25 fps 实时口径的 0.71×，不达标）** | **440 ms（batch-1 fp16 实时口径，首帧含 unet 预热）** | 逐帧计算 p50 32.4 / p95 73.3 ms（batch 8 口径 p50 317 / p95 650 ms） | **显存 7.0 GB torch 峰值 / 卡峰 7.5 GB**（batch-1 fp16；batch-8 fp32 口径 20.4 GB / 卡峰 23.6 GB 贴线） | 同机 3090 GPU1，真管线（mmpose dwpose 关键点 + 256 px 去噪 + face parsing 合成），268 帧 267 帧全量；模型加载 7.2 s、音频特征 0.9 s、预处理 17 s（离线侧一次性） |

**结论（B 实时性是否达到「可弃 A」口径）**：**达到。**B 轨口型驱动 18× 实时
余量、逐帧 3 ms 级、零显存 CPU 侧车，首帧延迟百 ms 级在 turn 级 2 s 门内宽余；
肢体扩展链路（BlazePose→19 关节重定向）同机 3.4× 实时冒烟通过。A 轨对照
MuseTalk 同机同卡：17.8 fps 不达标 25 fps 实时门、首帧 440 ms、显存 7 GB——
三个维度全输给 B 的「0 显存 + 18× 余量 + 3 ms 逐帧」组合，**弃 A 拍板维持成立**。
（A 轨离线 batch-8 fp32 口径 12.1 fps / 首帧 2.52 s / 显存 20.4 GB，贴 3090 线，
与 validation §6.1 「2×3090 贴线」互证。）

## 判据核验（弃 A 两条件）


| 条件 | 核验 | 结论 |
|---|---|---|
| B 支持肢体同步扩展 | B 的肢体 = 骨骼重定向：VRM/Live2D 自带 armature，驱动源 BlazePose 关键点侧车**已登记在案**（§6.1 轻量感知行，CPU 实时）；A 的 512×512 头肩画幅接肢体是零现成件（validation §6.1 只有头渲染行，无全身行） | **成立** |
| B 实时性更高 | B 参数帧流侧车 MB 级 CPU 实时 vs A 的 2–4 GiB 显存 GPU 扩散渲染、3090 贴线、Mac 慢 20× | **成立** |

**拍板口径**：两条件均成立 → **弃 A 为主实现轨**；A 转对照行——能力行与
注册位登记为 historical（8998 历史位先例），不实现、不删行，将来要写实
真人形象时按 on-demand 重登记。A 的唯一保留价值是「真人照片即可开口」的
低门槛形象来源，记档在对照行注释里，不进现役表。

## 不做（防手痒）

- **不为 420 新开接触面/层/游标**：口型全部收敛在第 6 接口位的可选帧字段 + 侧车注册行（三接触面与四层不动，同 8.2.12 先例）
- **不在 NarrativeStudio 侧做渲染**：Studio 只管形象↔实体绑定的数据位；渲染是编排层帧流消费端（NarratSphere/播放端）的事
- **口型不进硬需求路由**：软需求回落纪律，拉不起侧车不拒课
- **A 轨不实现**：historical 登记封笔，重开要主人拍板

## 验收（设计稿落地时的门）

- 能力行注册：`voice.lipsync.viseme-arkit:on-demand` 进 100 画像现役表，命名过 `validate_capability` 三段式裁判
- 契约回落：注册行缺失时帧不带 lipsync 字段、与插桩前逐字段同形（门控测试照 8.2.12 的退化与向后兼容例做）
- 形象绑定：一个 PERSON 实体绑一个 avatar_id 走通 knowsphere 导出，重复导出不换 id
- 延迟账：B realtime 行的两个 UNMEASURED 数进 W 系列测量窗，测后回填本表——回填前不宣称达标