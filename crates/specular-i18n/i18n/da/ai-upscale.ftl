# machine-drafted, needs native review
settings-ai-upscale = AI-opskalering
settings-ai-upscale-help = Forstør et foto eller reparer komprimering efter behov via Opskalér billede…, Konvertér eller Eksportér. Kører aldrig automatisk.
settings-ai-upscale-size = Model
settings-ai-upscale-size-help = 4× Nomos WebPhoto passer til de fleste fotos. Real-ESRGAN General v3 er lille og hurtig; 4× BHI DAT-2 bevarer den fineste naturlige tekstur.
settings-ai-upscale-size-recommended = Standard
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = AI-opskalering
settings-convert-ai-upscale-help = Brug en installeret lokal AI-opskaleringsmodel i stedet for klassisk omskalering ved forstørrelse af billeder.
settings-convert-ai-upscale-model = AI-opskaleringsmodel
settings-convert-ai-upscale-model-help = Id for den installerede lokale AI-opskaleringsmodel. Tom bruger den primære installerede model.
convert-ai-upscale-classic = Klassisk
convert-ai-upscale-missing = Ikke installeret (Lokal AI)
convert-ai-upscale-default = AI (standard)
palette-upscale = Opskalér billede…
palette-upscale-help = Forstør eller reparer dette billede én gang med Lokal AI, sammenlign live og gem en kopi.
upscale-title = AI-opskalering
upscale-needs-model = Hent AI-opskalering i Indstillinger › Lokal AI først
upscale-open-settings = Åbn indstillinger for Lokal AI…
upscale-loading = Indlæser { $model }…
upscale-progress = Opskalerer med { $model }… { $done } / { $total }
upscale-saving = Gemmer kopi…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Opskalering mislykkedes: { $reason }
upscale-before-after = Før / Efter
upscale-split = Delt visning
upscale-original = Original
upscale-upscaled = Opskaleret
upscale-save = Gem kopi…
upscale-save-title = Gem opskaleret kopi
upscale-saved = Gemte { $file }
upscale-save-failed = Kunne ikke gemme opskaleret kopi: { $reason }
upscale-stop = Stop
upscale-retry = Prøv igen
upscale-done = Færdig
ai-network-off-title = Netværket er slået fra
ai-network-off-state = Netværk fra
ai-open-privacy = Åbn Privatliv…
upscale-progress-eta = Opskalerer med { $model }… { $done } / { $total } · ca. { $time } tilbage
upscale-large-scaled = Stort billede: { $sw } × { $sh } → { $w } × { $h }. Zoom ind for at opskalere et mindre område.
upscale-large-same = Stort billede: { $w } × { $h }. Zoom ind for at opskalere et mindre område.
upscale-preview-center = { $tiles ->
    [one] Forhåndsvis midten (1 felt)
   *[other] Forhåndsvis midten ({ $tiles } felter)
}
upscale-upscale-view = { $tiles ->
    [one] Opskaler visning (1 felt)
   *[other] Opskaler visning ({ $tiles } felter)
}
upscale-full-image = { $tiles ->
    [one] Hele billedet (1 felt)
   *[other] Hele billedet ({ $tiles } felter)
}
