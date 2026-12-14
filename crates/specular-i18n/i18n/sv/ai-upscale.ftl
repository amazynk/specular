# machine-drafted, needs native review
settings-ai-upscale = AI-uppskalning
settings-ai-upscale-help = Förstora ett foto eller reparera komprimering vid behov via Skala upp bild…, Konvertera eller Exportera. Körs aldrig automatiskt.
settings-ai-upscale-size = Modell
settings-ai-upscale-size-help = 4× Nomos WebPhoto passar de flesta foton. Real-ESRGAN General v3 är liten och snabb; 4× BHI DAT-2 bevarar den finaste naturliga strukturen.
settings-ai-upscale-size-recommended = Standard
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = AI-uppskalning
settings-convert-ai-upscale-help = Använd en installerad lokal AI-uppskalningsmodell i stället för klassisk omsampling när bilder förstoras.
settings-convert-ai-upscale-model = AI-uppskalningsmodell
settings-convert-ai-upscale-model-help = Identifierare för den installerade lokala AI-uppskalningsmodellen. Tomt använder den primära installerade modellen.
convert-ai-upscale-classic = Klassisk
convert-ai-upscale-missing = Inte installerad (Lokal AI)
convert-ai-upscale-default = AI (standard)
palette-upscale = Skala upp bild…
palette-upscale-help = Förstora eller reparera bilden en gång med Lokal AI, jämför direkt och spara en kopia.
upscale-title = AI-uppskalning
upscale-needs-model = Hämta AI-uppskalning under Inställningar › Lokal AI först
upscale-open-settings = Öppna inställningar för Lokal AI…
upscale-loading = Läser in { $model }…
upscale-progress = Skalar upp med { $model }… { $done } / { $total }
upscale-saving = Sparar kopia…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Uppskalningen misslyckades: { $reason }
upscale-before-after = Före / Efter
upscale-split = Delad vy
upscale-original = Original
upscale-upscaled = Uppskalad
upscale-save = Spara kopia…
upscale-save-title = Spara uppskalad kopia
upscale-saved = Sparade { $file }
upscale-save-failed = Kunde inte spara den uppskalade kopian: { $reason }
upscale-stop = Stoppa
upscale-retry = Försök igen
upscale-done = Klar
ai-network-off-title = Nätverket är avstängt
ai-network-off-state = Nätverk av
ai-open-privacy = Öppna Integritet…
upscale-progress-eta = Skalar upp med { $model }… { $done } / { $total } · ungefär { $time } kvar
upscale-large-scaled = Stor bild: { $sw } × { $sh } → { $w } × { $h }. Zooma in för att skala upp ett mindre område.
upscale-large-same = Stor bild: { $w } × { $h }. Zooma in för att skala upp ett mindre område.
upscale-preview-center = { $tiles ->
    [one] Förhandsvisa mitten (1 ruta)
   *[other] Förhandsvisa mitten ({ $tiles } rutor)
}
upscale-upscale-view = { $tiles ->
    [one] Skala upp vy (1 ruta)
   *[other] Skala upp vy ({ $tiles } rutor)
}
upscale-full-image = { $tiles ->
    [one] Hela bilden (1 ruta)
   *[other] Hela bilden ({ $tiles } rutor)
}
