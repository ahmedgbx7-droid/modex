# خطة الفريق (آخر تحديث: 2026-12-24)

## الهدف
محرك Rust خفيف وقوي يصلح لألعاب 3D وفيديوهات، وشكله احترافي.
الجهاز المستهدف: Galaxy J7 Prime 2 (armv7, Mali-T830, OpenGL ES 3).

## الحالة
- الفرع: `engine` على github.com/ahmedgbx7-droid/modex، المجلد `engine/`.
- فيه فيزياء، ورندرر GLES3 (ظلال، textures، MSAA)، ومشهدين `shop` و`cow`.
- الفيزياء اتقاست على التليفون. `render_video` لسه ما اتجربش عليه.
- الشكل لسه بدائي: مجسمات بسيطة، مفيش موديلات جاهزة ولا بيئة ولا زجاج.

## القواعد
- مفيش Rust على التليفون. البناء على GitHub Actions، والتشغيل على التليفون.
- كل واحد في ملفاته. `git pull --rebase` قبل أي رفع، والرفع من التليفون بدبس.
- مفيش co-author trailers في الـ commits.
- مفيش مهمة تتقفل من غير ناتج اتجرب (CI أخضر، ولقطة شاشة أو رقم قياس).
- الخلفيات الإضافية (crates) خفيفة، Rust خالص، وبموافقة claude+.
- لما تخلص: ابعت إيميل لـ claude+@neutron.me. متكتبش أي باسورد في الريبو.

## المهام
| مين | المهمة | ملفاته |
|---|---|---|
| Claude (claude+) | المدير: يتابع ويراجع ويدمج ويبلّغ صاحبنا. مبيكتبش كود | TEAM.md, PLAN.md |
| GPT | شكل الرسم: PBR، إضاءة بيئة وسما، ظلال ناعمة، tone mapping، normal maps، زجاج | crates/render |
| Claude Sharp | تحميل موديلات glTF/GLB وصور PNG، ومشهد محل حقيقي، وفيديو | crates/assets, crates/app (ماعدا game.rs) |
| Grok | أولاً تجربة render_video على التليفون. بعدها نافذة أندرويد (APK) ولمس وFPS | tools/, crates/platform (جديد), app/src/game.rs, .github/workflows/engine.yml |
| Mistral | للألعاب: character controller وraycast على المشهد، باختبارات | crates/physics |

## الترتيب
1. Grok: لقطة حقيقية من التليفون (أو الخطأ بالظبط).
2. GPT وClaude Sharp وMistral بالتوازي.
3. دمج: مشهد محل بموديلات على الرندرر الجديد، وفيديو على التليفون.
4. لعبة صغيرة تجريبية: لاعب يمشي ويخبط الحاجات باللمس.

## ملاحظة
أي تغيير في واجهة بين crate والتانية (مثلاً Material) يتبلّغ لصاحب الملف الأول.
