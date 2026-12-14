# machine-drafted, needs native review
settings-ai-upscale = تكبير بالذكاء الاصطناعي
settings-ai-upscale-help = تكبير صورة أو إصلاح الضغط عند الطلب عبر «تكبير الصورة…» أو التحويل أو التصدير. لا يعمل تلقائيًا.
settings-ai-upscale-size = النموذج
settings-ai-upscale-size-help = يناسب 4× Nomos WebPhoto معظم الصور. نموذج Real-ESRGAN General v3 صغير وسريع، ويحافظ 4× BHI DAT-2 على أدق التفاصيل الطبيعية.
settings-ai-upscale-size-recommended = الافتراضي
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = تكبير بالذكاء الاصطناعي
settings-convert-ai-upscale-help = استخدام نموذج تكبير محلي مثبت بالذكاء الاصطناعي بدل إعادة التحجيم التقليدية عند تكبير الصور.
settings-convert-ai-upscale-model = نموذج التكبير بالذكاء الاصطناعي
settings-convert-ai-upscale-model-help = معرّف نموذج التكبير المثبت في الذكاء الاصطناعي المحلي. القيمة الفارغة تستخدم النموذج الأساسي المثبت.
convert-ai-upscale-classic = تقليدية
convert-ai-upscale-missing = غير مثبّت (الذكاء الاصطناعي المحلي)
convert-ai-upscale-default = ذكاء اصطناعي (الافتراضي)
palette-upscale = تكبير الصورة…
palette-upscale-help = تكبير هذه الصورة أو إصلاحها مرة واحدة بالذكاء الاصطناعي المحلي مع معاينة فورية وحفظ نسخة.
upscale-title = تكبير بالذكاء الاصطناعي
upscale-needs-model = نزّل التكبير بالذكاء الاصطناعي من الإعدادات › الذكاء الاصطناعي المحلي أولًا
upscale-open-settings = فتح إعدادات الذكاء الاصطناعي المحلي…
upscale-loading = جارٍ تحميل { $model }…
upscale-progress = جارٍ التكبير باستخدام { $model }… { $done } / { $total }
upscale-saving = جارٍ حفظ النسخة…
upscale-ready-scaled = { $model } · { $sw } × { $sh } ← { $w } × { $h } · { $seconds } ث ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } ث ({ $engine })
upscale-failed = تعذّر التكبير: { $reason }
upscale-before-after = قبل / بعد
upscale-split = تقسيم
upscale-original = الأصلية
upscale-upscaled = المكبّرة
upscale-save = حفظ نسخة…
upscale-save-title = حفظ نسخة مكبّرة
upscale-saved = تم حفظ { $file }
upscale-save-failed = تعذّر حفظ النسخة المكبّرة: { $reason }
upscale-stop = إيقاف
upscale-retry = إعادة المحاولة
upscale-done = تم
ai-network-off-title = الشبكة متوقفة
ai-network-off-state = الشبكة متوقفة
ai-open-privacy = فتح الخصوصية…
upscale-progress-eta = جارٍ التكبير باستخدام { $model }… { $done } / { $total } · يتبقى نحو { $time }
upscale-large-scaled = صورة كبيرة: { $sw } × { $sh } → { $w } × { $h }. قرّب لتكبير منطقة أصغر.
upscale-large-same = صورة كبيرة: { $w } × { $h }. قرّب لتكبير منطقة أصغر.
upscale-preview-center = { $tiles ->
    [zero] معاينة الوسط (0 مربعات)
    [one] معاينة الوسط (مربع واحد)
    [two] معاينة الوسط (مربعان)
    [few] معاينة الوسط ({ $tiles } مربعات)
    [many] معاينة الوسط ({ $tiles } مربعاً)
   *[other] معاينة الوسط ({ $tiles } مربع)
}
upscale-upscale-view = { $tiles ->
    [zero] تكبير العرض (0 مربعات)
    [one] تكبير العرض (مربع واحد)
    [two] تكبير العرض (مربعان)
    [few] تكبير العرض ({ $tiles } مربعات)
    [many] تكبير العرض ({ $tiles } مربعاً)
   *[other] تكبير العرض ({ $tiles } مربع)
}
upscale-full-image = { $tiles ->
    [zero] الصورة كاملة (0 مربعات)
    [one] الصورة كاملة (مربع واحد)
    [two] الصورة كاملة (مربعان)
    [few] الصورة كاملة ({ $tiles } مربعات)
    [many] الصورة كاملة ({ $tiles } مربعاً)
   *[other] الصورة كاملة ({ $tiles } مربع)
}
