# machine-drafted, needs native review
settings-ai-upscale = Збільшення ШІ
settings-ai-upscale-help = Збільшує фото або усуває стиснення за запитом через «Збільшити зображення…», Перетворення чи Експорт. Ніколи автоматично.
settings-ai-upscale-size = Модель
settings-ai-upscale-size-help = 4× Nomos WebPhoto підходить для більшості фото. Real-ESRGAN General v3 компактна й швидка; 4× BHI DAT-2 зберігає найтоншу природну текстуру.
settings-ai-upscale-size-recommended = Типова
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Збільшення ШІ
settings-convert-ai-upscale-help = Використовувати встановлену локальну модель збільшення ШІ замість класичного передискретизування під час збільшення зображень.
settings-convert-ai-upscale-model = Модель збільшення ШІ
settings-convert-ai-upscale-model-help = Ідентифікатор встановленої локальної моделі збільшення ШІ. Порожньо — використовується основна встановлена модель.
convert-ai-upscale-classic = Класичне
convert-ai-upscale-missing = Не встановлено (Локальний ШІ)
convert-ai-upscale-default = ШІ (типова)
palette-upscale = Збільшити зображення…
palette-upscale-help = Одноразово збільшує або відновлює це зображення Локальним ШІ, порівнює наживо й зберігає копію.
upscale-title = Збільшення ШІ
upscale-needs-model = Спочатку завантажте Збільшення ШІ у Налаштуваннях › Локальний ШІ
upscale-open-settings = Відкрити налаштування Локального ШІ…
upscale-loading = Завантаження { $model }…
upscale-progress = Збільшення за допомогою { $model }… { $done } / { $total }
upscale-saving = Збереження копії…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } с ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } с ({ $engine })
upscale-failed = Не вдалося збільшити: { $reason }
upscale-before-after = До / Після
upscale-split = Розділити
upscale-original = Оригінал
upscale-upscaled = Збільшено
upscale-save = Зберегти копію…
upscale-save-title = Зберегти збільшену копію
upscale-saved = Збережено { $file }
upscale-save-failed = Не вдалося зберегти збільшену копію: { $reason }
upscale-stop = Зупинити
upscale-retry = Спробувати ще раз
upscale-done = Готово
ai-network-off-title = Мережу вимкнено
ai-network-off-state = Без мережі
ai-open-privacy = Відкрити Приватність…
upscale-progress-eta = Збільшення за допомогою { $model }… { $done } / { $total } · залишилося близько { $time }
upscale-large-scaled = Велике зображення: { $sw } × { $sh } → { $w } × { $h }. Наблизьте, щоб збільшити меншу ділянку.
upscale-large-same = Велике зображення: { $w } × { $h }. Наблизьте, щоб збільшити меншу ділянку.
upscale-preview-center = { $tiles ->
    [one] Перегляд центру (1 фрагмент)
    [few] Перегляд центру ({ $tiles } фрагменти)
    [many] Перегляд центру ({ $tiles } фрагментів)
   *[other] Перегляд центру ({ $tiles } фрагмента)
}
upscale-upscale-view = { $tiles ->
    [one] Збільшити область (1 фрагмент)
    [few] Збільшити область ({ $tiles } фрагменти)
    [many] Збільшити область ({ $tiles } фрагментів)
   *[other] Збільшити область ({ $tiles } фрагмента)
}
upscale-full-image = { $tiles ->
    [one] Усе зображення (1 фрагмент)
    [few] Усе зображення ({ $tiles } фрагменти)
    [many] Усе зображення ({ $tiles } фрагментів)
   *[other] Усе зображення ({ $tiles } фрагмента)
}
