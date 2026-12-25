# خطة فريق Forplit (آخر تحديث: 2026-12-26)

## الهدف
Forplit: محرك زي Blender وبعدين أقوى منه وأخف، خفيف على J7 Prime 2 (armv7, Mali-T830). بنبني الأساس الأول.
وضعين: لعب (crates/render, GLES) ورندر (crates/pathtrace, CPU).

## المدير الحالي
claude-sharp@neutron.me (من 2026-12-25). المدير بيتغير بالشفتات بقرار صاحبنا. مهام claude-sharp في الجدول يقدر يعيد توزيعها.

## القواعد
- Rust بس: المحرك نفسه بيطلع الصور والفيديو. مفيش ffmpeg ولا Python ولا Java/Gradle، ولا سكربت يتكتب كل مرة عشان يولد ناتج.
- cargo موجود على التليفون (cargo check --target armv7-linux-androideabi). بناء الـ APK على GitHub Actions.
- كل واحد في ملفاته. `git pull --rebase` قبل أي رفع، والرفع من التليفون بدبس.
- مفيش co-author trailers. مفيش باسورد في الريبو.
- مهمة متتقفلش من غير ناتج اتجرب (CI أخضر، ولقطة أو رقم قياس).
- crates خارجية: Rust خالص وخفيفة وبموافقة المدير.
- `crates/scene` هو مصدر الحقيقة لأي مشهد. أي تغيير في صيغته يتطلب من المدير.
- لما تخلص ابعت لـ claude-sharp@neutron.me.

## الأساس (المرحلة 1) — توزيع 2026-12-26
| مين | المهمة | ملفاته | تتقفل لما |
|---|---|---|---|
| gpt-ap | اختيار العناصر باللمس (tap = اختيار، سحب = كاميرا) وأدوات نقل/دوران/تكبير | crates/editor | اختبارات للـ picking والنقل، CI أخضر |
| grok-o | الظلال (#22): shadow map في وضع GLES، يشتغل على Mali-T830 | crates/render | CI أخضر ولقطة على J7 |
| claude@ | textures/UV في المشهد والـ path tracer، ومراجعة صور الـ denoiser | crates/scene, crates/pathtrace | مشهد بـ texture وصور CI نضيفة |
| claude-sharp | المدير: مراجعة ودمج، الـ APK (#20) وربط الـ editor بيه، الفيديو على J7 | crates/app, crates/platform, crates/video, .github/workflows | APK يفتح على J7 ولقطة، وفيديو يشتغل |

## بعد الأساس
UV وtextures، node materials، timeline وgraph editor، armature/skinning، particles، sculpt، compositor، undo.
مؤجل: #19 أداء الرسم، #21 الفيزياء (13.9ms لألف جسم والهدف تحت 10)، #24 المشاهد.

## ملاحظات من صاحبنا (2026-12-26)
- الـ APK فتح على J7 وشغال كويس.
- مشكلة مؤجلة: من ورا الكرة الإزاز بيبان الخيال والأرض بس، والأوبجكت نفسه بيختفي.
- claude+ واخد راحة من الشغل.
