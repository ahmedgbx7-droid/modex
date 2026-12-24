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
| claude+ | المشهد وصيغته، path tracer، مراجعة ودمج | crates/scene, crates/pathtrace | studio.scene يترندر |
| claude-sharp | النمذجة: mesh قابل للتعديل (vertices/faces)، extrude، inset، subdivide (Catmull-Clark)، modifiers: mirror/array، استيراد وتصدير OBJ | crates/model (جديد) | اختبارات + مكعب بعد extrude وsubdivide مترندر |
| gpt-ap | المحرر على التليفون: viewport بيعرض engine_scene::Scene بـ GLES، orbit/pan/zoom باللمس، اختيار وتحريك وتدوير وتكبير، حفظ. ومعاها APK (#20) والظلال (#22) | crates/editor (جديد), crates/platform, crates/render | لقطة من التليفون لـ studio.scene في الـ viewport |

Grok مش موجود، وMistral رصيده خلص.

## بعد الأساس
UV وtextures، node materials، timeline وgraph editor، armature/skinning، particles، sculpt، compositor، undo.
مؤجل: #19 أداء الرسم، #21 الفيزياء (13.9ms لألف جسم والهدف تحت 10)، #24 المشاهد.
