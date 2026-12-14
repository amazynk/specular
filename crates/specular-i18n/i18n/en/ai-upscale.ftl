# Specular — AI upscaling and compression repair (Local AI pack, viewer, Convert, Export). English.
settings-ai-upscale = AI upscale
settings-ai-upscale-help = Enlarge a photo or repair compression on demand via Upscale image…, Convert, or Export. Never runs automatically.
settings-ai-upscale-size = Model
settings-ai-upscale-size-help = 4× Nomos WebPhoto suits most photos. Real-ESRGAN General v3 is tiny and fast; 4× BHI DAT-2 preserves the finest natural texture.
settings-ai-upscale-size-recommended = Default
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = AI upscale
settings-convert-ai-upscale-help = Use an installed Local AI upscale model instead of classic resampling when enlarging images.
settings-convert-ai-upscale-model = AI upscale model
settings-convert-ai-upscale-model-help = Installed Local AI upscale model identifier. Empty uses the primary installed model.
convert-ai-upscale-classic = Classic
convert-ai-upscale-missing = Not installed (Local AI)
convert-ai-upscale-default = AI (default)
palette-upscale = Upscale image…
palette-upscale-help = Enlarge or repair this image once with Local AI, compare live, and save a copy.
upscale-title = AI upscale
upscale-needs-model = Download AI upscale in Settings › Local AI first
upscale-open-settings = Open Local AI settings…
upscale-loading = Loading { $model }…
upscale-progress = Upscaling with { $model }… { $done } / { $total }
upscale-saving = Saving copy…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Upscale failed: { $reason }
upscale-before-after = Before / After
upscale-split = Split
upscale-original = Original
upscale-upscaled = Upscaled
upscale-save = Save copy…
upscale-save-title = Save upscaled copy
upscale-saved = Saved { $file }
upscale-save-failed = Could not save upscaled copy: { $reason }
upscale-stop = Stop
upscale-retry = Try again
upscale-done = Done
ai-network-off-title = Network is off
ai-network-off-state = Network off
ai-open-privacy = Open Privacy…
upscale-progress-eta = Upscaling with { $model }… { $done } / { $total } · about { $time } left
upscale-large-scaled = Large image: { $sw } × { $sh } → { $w } × { $h }. Zoom in to upscale a smaller area.
upscale-large-same = Large image: { $w } × { $h }. Zoom in to upscale a smaller area.
upscale-preview-center = { $tiles ->
    [one] Preview centre (1 tile)
   *[other] Preview centre ({ $tiles } tiles)
}
upscale-upscale-view = { $tiles ->
    [one] Upscale view (1 tile)
   *[other] Upscale view ({ $tiles } tiles)
}
upscale-full-image = { $tiles ->
    [one] Full image (1 tile)
   *[other] Full image ({ $tiles } tiles)
}
