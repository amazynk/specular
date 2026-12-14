# machine-drafted, needs native review
settings-ai-upscale = Zvětšení AI
settings-ai-upscale-help = Zvětší fotografii nebo opraví kompresi na vyžádání přes Zvětšit obrázek…, Převod nebo Export. Neběží automaticky.
settings-ai-upscale-size = Model
settings-ai-upscale-size-help = 4× Nomos WebPhoto vyhovuje většině fotografií. Real-ESRGAN General v3 je malý a rychlý; 4× BHI DAT-2 zachovává nejjemnější přirozenou strukturu.
settings-ai-upscale-size-recommended = Výchozí
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Zvětšení AI
settings-convert-ai-upscale-help = Použít nainstalovaný místní model AI pro zvětšování místo klasického převzorkování.
settings-convert-ai-upscale-model = Model zvětšení AI
settings-convert-ai-upscale-model-help = Identifikátor nainstalovaného modelu zvětšení v Místní AI. Prázdné použije hlavní nainstalovaný model.
convert-ai-upscale-classic = Klasické
convert-ai-upscale-missing = Nenainstalováno (Místní AI)
convert-ai-upscale-default = AI (výchozí)
palette-upscale = Zvětšit obrázek…
palette-upscale-help = Jednorázově zvětší nebo opraví tento obrázek pomocí Lokální AI, porovná naživo a uloží kopii.
upscale-title = Zvětšení AI
upscale-needs-model = Nejprve si stáhněte Zvětšení AI v Nastavení › Lokální AI
upscale-open-settings = Otevřít nastavení Lokální AI…
upscale-loading = Načítání { $model }…
upscale-progress = Zvětšování pomocí { $model }… { $done } / { $total }
upscale-saving = Ukládání kopie…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Zvětšení selhalo: { $reason }
upscale-before-after = Před / Po
upscale-split = Rozdělit
upscale-original = Originál
upscale-upscaled = Zvětšeno
upscale-save = Uložit kopii…
upscale-save-title = Uložit zvětšenou kopii
upscale-saved = Uloženo { $file }
upscale-save-failed = Nepodařilo se uložit zvětšenou kopii: { $reason }
upscale-stop = Zastavit
upscale-retry = Zkusit znovu
upscale-done = Hotovo
ai-network-off-title = Síť je vypnutá
ai-network-off-state = Síť vypnuta
ai-open-privacy = Otevřít Soukromí…
upscale-progress-eta = Zvětšování pomocí { $model }… { $done } / { $total } · zbývá asi { $time }
upscale-large-scaled = Velký obrázek: { $sw } × { $sh } → { $w } × { $h }. Přibližte pro zvětšení menší oblasti.
upscale-large-same = Velký obrázek: { $w } × { $h }. Přibližte pro zvětšení menší oblasti.
upscale-preview-center = { $tiles ->
    [one] Náhled středu (1 dlaždice)
    [few] Náhled středu ({ $tiles } dlaždice)
    [many] Náhled středu ({ $tiles } dlaždice)
   *[other] Náhled středu ({ $tiles } dlaždic)
}
upscale-upscale-view = { $tiles ->
    [one] Zvětšit zobrazení (1 dlaždice)
    [few] Zvětšit zobrazení ({ $tiles } dlaždice)
    [many] Zvětšit zobrazení ({ $tiles } dlaždice)
   *[other] Zvětšit zobrazení ({ $tiles } dlaždic)
}
upscale-full-image = { $tiles ->
    [one] Celý obrázek (1 dlaždice)
    [few] Celý obrázek ({ $tiles } dlaždice)
    [many] Celý obrázek ({ $tiles } dlaždice)
   *[other] Celý obrázek ({ $tiles } dlaždic)
}
