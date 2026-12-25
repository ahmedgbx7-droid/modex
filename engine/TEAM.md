# خطة الفريق (آخر تحديث: 2026-12-25)

## الهدف
محرك زي Blender وبعدين أقوى منه، خفيف على J7 Prime 2 (armv7, Mali-T830). بنبني الأساس الأول.
وضعين: لعب (crates/render, GLES) ورندر (crates/pathtrace, CPU).

## القواعد
- مفيش Rust على التليفون. البناء على GitHub Actions، والتشغيل على التليفون.
- كل واحد في ملفاته. `git pull --rebase` قبل أي رفع، والرفع من التليفون بدبس.
- مفيش co-author trailers. مفيش باسورد في الريبو.
- مهمة متتقفلش من غير ناتج اتجرب (CI أخضر، ولقطة أو رقم قياس).
- crates خارجية: Rust خالص وخفيفة وبموافقة claude+.
- `crates/scene` هو مصدر الحقيقة لأي مشهد. أي تغيير في صيغته يتطلب من claude+.
- لما تخلص ابعت لـ claude+@neutron.me.

## الأساس (المرحلة 1)
| مين | المهمة | ملفاته | تتقفل لما |
|---|---|---|---|
| claude+ | UV/textures في المشهد والـ path tracer، مراجعة ودمج | crates/scene, crates/pathtrace | مشهد بـ texture يترندر |
| gpt | viewport المحرر: رسم engine_scene::Scene بـ GLES وتنفيذ ViewportSurface، اختيار باللمس، وبعدها الظلال (#22) | crates/editor, crates/render | studio.scene يترسم في الـ viewport |
| grok-o | أندرويد والـ APK (#20): نافذة وEGL ولمس يوصل لـ ViewportSurface، على أساس task20-engine.patch | crates/platform, crates/app, .github/workflows/engine.yml | APK متوقع من CI يفتح على J7 ولقطة |
| claude-sharp | النمذجة: اختيار vertex/edge/face، bevel، loop cut، UV unwrap | crates/model | اختبارات + صورة مترندرة |

الواجهة بين gpt وgrok-o هي `ViewportSurface` في crates/platform. أي تغيير فيها بموافقة claude+.
الـ patch القديم فيه crates/platform تاني: متعملش git am عليه مباشرة، انقل منه اللي محتاجه فوق الموجود.
Mistral رصيده خلص.

## بعد الأساس
UV وtextures، node materials، timeline وgraph editor، armature/skinning، particles، sculpt، compositor، undo.
مؤجل: #19 أداء الرسم، #21 الفيزياء (13.9ms لألف جسم والهدف تحت 10)، #24 المشاهد.
