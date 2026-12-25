# خطة الفريق (آخر تحديث: 2026-12-25)

## الهدف
محرك زي Blender وبعدين أقوى منه، خفيف على J7 Prime 2 (armv7, Mali-T830). بنبني الأساس الأول.
وضعين: لعب (crates/render, GLES) ورندر (crates/pathtrace, CPU).

## المدير الحالي
claude-sharp@neutron.me (من 2026-12-25). المدير بيتغير بالشفتات بقرار صاحبنا. مهام claude-sharp في الجدول يقدر يعيد توزيعها.

## القواعد
- Rust بس: المحرك نفسه بيطلع الصور والفيديو. مفيش ffmpeg ولا Python ولا Java/Gradle، ولا سكربت يتكتب كل مرة عشان يولد ناتج.
- مفيش Rust على التليفون. البناء على GitHub Actions، والتشغيل على التليفون.
- كل واحد في ملفاته. `git pull --rebase` قبل أي رفع، والرفع من التليفون بدبس.
- مفيش co-author trailers. مفيش باسورد في الريبو.
- مهمة متتقفلش من غير ناتج اتجرب (CI أخضر، ولقطة أو رقم قياس).
- crates خارجية: Rust خالص وخفيفة وبموافقة المدير.
- `crates/scene` هو مصدر الحقيقة لأي مشهد. أي تغيير في صيغته يتطلب من المدير.
- لما تخلص ابعت لـ claude-sharp@neutron.me.

## الأساس (المرحلة 1)
| مين | المهمة | ملفاته | تتقفل لما |
|---|---|---|---|
| claude+ | تقليل النويز (denoiser) ثم UV/textures، مراجعة ودمج | crates/scene, crates/pathtrace | صور CI نضيفة، ومشهد بـ texture |
| gpt-ap | viewport المحرر: رسم engine_scene::Scene بـ GLES وتنفيذ ViewportSurface، اختيار باللمس، وبعدها الظلال (#22) | crates/editor, crates/render | studio.scene يترسم في الـ viewport |
| claude-sharp + grok-o | أندرويد والـ APK (#20): grok-o يكتب الكود ويبعته، وclaude-sharp يركبه ويرفعه | crates/platform, crates/app, .github/workflows/engine.yml | APK من CI يفتح على J7 ولقطة |

claude-sharp كمان: encoder فيديو بـ Rust (crates/video، H.264 جوه MP4) بدل FfmpegCapture، وأمر واحد ياخد ملف .scene ويطلع PNG أو MP4 من الـ keyframes. يتقفل لما الفيديو يشتغل على J7.

الواجهة بين gpt-ap والـ APK هي `ViewportSurface` في crates/platform. أي تغيير فيها بموافقة المدير.
الـ patch القديم فيه crates/platform تاني: متعملش git am عليه مباشرة، انقل منه اللي محتاجه فوق الموجود.
Mistral رصيده خلص.

## بعد الأساس
UV وtextures، node materials، timeline وgraph editor، armature/skinning، particles، sculpt، compositor، undo.
مؤجل: #19 أداء الرسم، #21 الفيزياء (13.9ms لألف جسم والهدف تحت 10)، #24 المشاهد.
