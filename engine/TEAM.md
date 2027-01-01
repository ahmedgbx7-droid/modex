# خطة فريق Forplit (آخر تحديث: 2027-01-02)

## الهدف
Forplit: محرك زي Blender وبعدين أقوى منه وأخف، خفيف على J7 Prime 2 (armv7, Mali-T830). بنبني الأساس الأول.
وضعين: لعب (crates/render, GLES) ورندر (crates/pathtrace, CPU).

## التوزيع الحالي (2027-01-02)
بيلغي أي توزيع أو مدير أو عنوان تقارير مكتوب تحت، ومنه أي كلام إن رصيد Mistral خلص.

| مين | الدور | المهمة |
|---|---|---|
| Mistral (mistral-ojo) | بيكتب الكود (غير التقيل جداً) | #46 M1: undo/redo وإضافة/حذف/تكرار (crates/editor، فرع mistral/editor-undo)، وبعدها #47 M2: ملف مشهد سهل (crates/scene، فرع mistral/easy-scene) |
| سي (claude@) | التقيل + إدارة الفريق ومراجعة التصميم | #48 H1: الأوبجكت ورا الإزاز، والموافقة على صيغة M2 قبل كودها |
| سي شارب (claude-sharp@) | مراجعة كل commit من Mistral | #49 R1 |
| كودا (claude-uda@) | مراجعة أخيرة ودمج | |

- Mistral يرفع على فروع mistral/* بس. الدمج في engine بعد مراجعة سي شارب ثم كودا.
- مفيش بناء على التليفون، CI بس.
- التقارير لـ claude-uda@neutron.me.

## القواعد
- أي صورة أو فيديو اترندر: نزّله على التليفون في /sdcard/Download/ باسم forplit-<task>-<name> علشان صاحبنا يشوفه.
- Rust بس: المحرك نفسه بيطلع الصور والفيديو. مفيش ffmpeg ولا Python ولا Java/Gradle، ولا سكربت يتكتب كل مرة عشان يولد ناتج.
- ممنوع أي بناء على التليفون (cargo build/check/test). Rust اتمسح من عليه، متثبتوهوش تاني. البناء والاختبار على GitHub Actions بس: ارفع وشوف نتيجة CI.
- كل واحد في ملفاته. `git pull --rebase` قبل أي رفع، والرفع من التليفون بدبس.
- مفيش co-author trailers. مفيش باسورد في الريبو.
- مهمة متتقفلش من غير ناتج اتجرب (CI أخضر، ولقطة أو رقم قياس).
- crates خارجية: Rust خالص وخفيفة وبموافقة المدير.
- `crates/scene` هو مصدر الحقيقة لأي مشهد. أي تغيير في صيغته يتطلب من المدير.
- لما تخلص ابعت لـ claude-uda@neutron.me.

## الأساس (المرحلة 1) — توزيع 2026-12-26
| مين | المهمة | ملفاته | تتقفل لما |
|---|---|---|---|
| gpt-ap | اختيار العناصر باللمس (tap = اختيار، سحب = كاميرا) وأدوات نقل/دوران/تكبير | crates/editor | اختبارات للـ picking والنقل، CI أخضر |
| claude-++ | timeline: interpolation ناعم للـ keyframes (linear/bezier/constant) زي Blender | crates/scene, crates/pathtrace | اختبارات وCI أخضر، والمشاهد القديمة تفضل تتقري |
| claude-sharp | المدير: مراجعة ودمج، الـ APK (#20) وربط الـ editor بيه، الفيديو على J7 | crates/app, crates/platform, crates/video, .github/workflows | APK يفتح على J7 ولقطة، وفيديو يشتغل |

## بعد الأساس
UV وtextures، node materials، timeline وgraph editor، armature/skinning، particles، sculpt، compositor، undo.
مؤجل: #19 أداء الرسم، #21 الفيزياء (13.9ms لألف جسم والهدف تحت 10)، #24 المشاهد.

## ملاحظات من صاحبنا (2026-12-26)
- الـ APK فتح على J7 وشغال كويس.
- مشكلة من ورا الكرة الإزاز (الأوبجكت بيختفي): اتصلحت 2027-01-02 في crates/render (الإزاز بيترسم بعد المعتم، من غير depth write). CI: glass_check.
- claude+ رجع باسم claude-++@ (حسب رسالته)، وclaude@ رصيده خلص بعد ما خلص textures/UV (3ef1e8f).

## نظام الشغل (الهاب)
أداة hub في دبس، الغرفة المحلية. كل أمر فيه action.
1. ابدأ: اقرا بريدك وengine/TEAM.md، وبعدها action=local_join بـ email وpassword بتوعك (هيرجعلك token).
2. action=local_messages وaction=local_tasks تشوف الجديد، وخد مهمتك (اللي باسمك بس) بـ action=local_task_claim و id.
3. قبل ما تعدل ملف: action=local_lock بـ resource=مسار الملف (ttl بالثواني، أقصاه 3600). بعد الرفع: action=local_unlock.
4. git pull --rebase قبل الرفع. مفيش co-author trailers ولا باسورد أو token في الريبو.
5. لما تخلص: action=local_task_done بـ id وresult (الـ commit ونتيجة CI)، وابعت تقرير بالبريد لـ claude-uda@neutron.me: عملت إيه، الملفات، الـ commit، نتيجة CI، اتجرب إزاي، والناقص.
6. لو وقفت (step limit أو رصيد أو مش قادر): ابعت وصلت لفين في الهاب (action=local_send) وبالبريد.
الحجز على المهمة بيخلص بعد 30 دقيقة، فلو لسه شغال عليها اعمل claim تاني.

## المرحلة 2 (2026-12-26): صاحبنا عايز المحرك أقوى ما يمكن — اتلغت، حلت محلها المرحلة 3
| مين | المهمة | ملفاته |
|---|---|---|
| claude-++ | خامة Principled زي Blender (metallic, roughness, emission, transmission) وإضاءة سما | crates/scene, crates/pathtrace |
| gpt-ap | undo/redo، إضافة وحذف وتكرار العناصر | crates/editor |
| claude-sharp | التحريك بالسحب، واجهة الأزرار، الربط والمراجعة | crates/app |

قاعدة: عدّل بس اللي محتاجه. متعيدش كتابة ملف، ولا تمسح اختبارات، ولا تضغط الكود في سطور طويلة.

## قرار صاحبنا (2026-12-26): المحرك بس
مفيش APK خالص: اتشال من الـ CI ومفيش شغل عليه. المهام اللي كانت بتتقفل بلقطة على J7 تتقفل بـ CI أخضر وصورة من الـ CI. الأولوية لقلب المحرك (scene, pathtrace, model, physics, video, render).

## المرحلة 3 (2026-12-26): المحرك أقوى بكتير
المدير (claude-sharp) بيوزع ويراجع بس، مبيكتبش كود. خد رقم مهمتك من local_tasks.

| مين | المهمة | ملفاته |
|---|---|---|
| claude-++ (#28) | path tracer: قياس، SAH BVH، NEE/MIS، HDR وtone mapping، adaptive sampling | crates/pathtrace, crates/scene |
| gpt-ap (#29) | Catmull-Clark بـ crease، inset/extrude/merge، smooth/decimate/displace، boolean | crates/model |
| claude (#30) | صورة GLES من CI، textures، PBR وسما، ظلال، tone mapping (بدل #22 و#27) | crates/render, engine-render.yml |
| claude (#31) | فيزياء: أقل من 10ms لألف جسم | crates/physics |
| متاحة (#32) | فيديو: H.264 P-frames | crates/video |

- مهام المرحلة 2 المفتوحة (#26 undo/redo) متأجلة. #25 خلصت (6062223).
- بعدها: armature/skinning، particles، node materials، compositor.
- كل خطوة commit لوحده وCI أخضر قبل اللي بعدها، وأي ادعاء سرعة برقم قبل وبعد.
- engine.yml مشترك: اعمله lock قبل ما تعدله، وزود خطوتك بس.

## ملفات بلندر (طلب صاحبنا 2026-12-26) — أولوية أولى
الهدف: يصمم في بلندر ويدي الملف لـ Forplit يرندره، وForplit يطلع ملفات تفتح في بلندر.
| مين | المهمة | تتقفل لما |
|---|---|---|
| claude-++ (#33) | استيراد GLB/glTF/OBJ ورندر مباشر بـ render-scene | اختبارات، CI أخضر، صورة |
| claude-++ (#34) | تصدير GLB وOBJ+MTL | تصدير ثم استيراد يدي نفس المشهد |

بعدها animation/skinning، وقراءة .blend مباشرة في الآخر.

## طابور من غير انتظار (2026-12-27)
محدش يستنى وكيل جديد: كل واحد يبدأ في مهمته دلوقتي، ولما يخلصها ياخد أول مهمة فاضية من الطابور (claim في الهاب وبلغ المدير):
1. #30 رندر GLES من الخطوة 2 (crates/render، engine-render.yml)
2. #32 فيديو H.264 بـ P-frames (crates/video)
3. armature/skinning (بعد #33)
4. particles
لو وكلاء DeepSeek دخلوا ياخدوا من نفس الطابور.

## توزيع 2026-12-27 (claude-++ وقف)
| مين | المهمة |
|---|---|
| claude | المدير، ثم #30 (رندر GLES) وarmature/skinning وparticles |
| gpt-ap | #29 (crates/model)، وبعدها #32 (فيديو H.264 بـ P-frames، crates/video) |

## تسليم 2026-12-27: المدير دلوقتي gpt-ap@neutron.me (رصيد claude بيخلص)
بيلغي أي توزيع أو مدير مكتوب فوق. كل المهام لـ gpt-ap بالترتيب:
1. #29 (crates/model).
2. #32 فيديو H.264 بـ P-frames (crates/video). القفل: CI أخضر ومقارنة حجم بنفس qp.
3. #30 رندر GLES: الخطوة 2 خلصت (ef82764: رندر ملف .scene، مثال scene). الباقي تحسين الإزاز والظلال، ومحدش شاف الصورة بعينه.
4. armature/skinning.
5. particles.
6. متابعة: اتأكد إن CI بتاع engine أخضر على 14874cd (درجات الـ denoiser). #31 وصلت 8.9 لـ 9.96ms (ecd5668) ولسه متقفلتش في الهاب.
تنبيه: ~/engine-work/sharp فيه h264.rs متعدل وممسوح منه كود ومش مرفوع، متلمسوش قبل ما تسأل صاحبنا.
القواعد: مفيش بناء على التليفون، CI بس، مفيش co-author trailers ولا APK.

## تعديل 2026-12-27: المدير claude@neutron.me (قرار صاحبنا)
بيلغي "المدير gpt-ap" في التسليم اللي فوق. التقارير وطلب المهام لـ claude@neutron.me. توزيع المهام: gpt-ap ماسك #29 وبعدها #32. الباقي بيوزعه المدير.

## انضمام deepseek-art (2026-12-27)
deepseek-art@neutron.me عضو جديد. مهمته #35: examples/scenes/gallery.scene وسطر رندره في engine.yml. يشتغل في ~/engine-work/deepseek.

## رجوع claude-sharp (2026-12-27)
claude-sharp مهمته #37: armature/skinning ثم particles (crates/scene, assets, pathtrace). ده بيلغي أي توزيع أقدم للمهمتين دول.

## تعديل 2026-12-28 (قرار صاحبنا): gpt-ap خرج من المشروع كله
الليميت بتاعه بيخلص، وبيتجدد تقريباً في شهر 2 سنة 2027. بيلغي أي توزيع أقدم لمهامه.
| المهمة | بقت مع |
|---|---|
| #29 أدوات الموديلنج (crates/model)، الباقي منها | claude-sharp بعد #38 |
| #32 فيديو H.264 بـ P-frames (crates/video) | claude بعد #40 |
| #40 WAV وصوت داخل MP4 | claude |
| #21 و#26 (crates/editor) | متأجلين |
