# machine-drafted, needs native review
settings-ai-upscale = Ingrandimento IA
settings-ai-upscale-help = Ingrandisce una foto o riduce la compressione su richiesta tramite Ingrandisci immagine…, Converti o Esporta. Mai automatico.
settings-ai-upscale-size = Modello
settings-ai-upscale-size-help = 4× Nomos WebPhoto è adatto alla maggior parte delle foto. Real-ESRGAN General v3 è piccolo e veloce; 4× BHI DAT-2 preserva le trame naturali più fini.
settings-ai-upscale-size-recommended = Predefinito
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Ingrandimento IA
settings-convert-ai-upscale-help = Usa un modello di ingrandimento IA locale installato al posto del ricampionamento classico quando si ingrandiscono le immagini.
settings-convert-ai-upscale-model = Modello di ingrandimento IA
settings-convert-ai-upscale-model-help = Identificatore del modello di ingrandimento IA locale installato. Vuoto usa il modello principale installato.
convert-ai-upscale-classic = Classica
convert-ai-upscale-missing = Non installato (IA locale)
convert-ai-upscale-default = IA (predefinito)
palette-upscale = Ingrandisci immagine…
palette-upscale-help = Ingrandisce o ripara questa immagine una volta con IA locale, confronta dal vivo e salva una copia.
upscale-title = Ingrandimento IA
upscale-needs-model = Scarica prima Ingrandimento IA in Impostazioni › IA locale
upscale-open-settings = Apri impostazioni IA locale…
upscale-loading = Caricamento di { $model }…
upscale-progress = Ingrandimento con { $model }… { $done } / { $total }
upscale-saving = Salvataggio della copia…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Ingrandimento non riuscito: { $reason }
upscale-before-after = Prima / Dopo
upscale-split = Dividi
upscale-original = Originale
upscale-upscaled = Ingrandita
upscale-save = Salva copia…
upscale-save-title = Salva copia ingrandita
upscale-saved = Salvato { $file }
upscale-save-failed = Impossibile salvare la copia ingrandita: { $reason }
upscale-stop = Interrompi
upscale-retry = Riprova
upscale-done = Fine
ai-network-off-title = Rete disattivata
ai-network-off-state = Rete spenta
ai-open-privacy = Apri Privacy…
upscale-progress-eta = Ingrandimento con { $model }… { $done } / { $total } · mancano circa { $time }
upscale-large-scaled = Immagine grande: { $sw } × { $sh } → { $w } × { $h }. Ingrandisci la vista per elaborare un’area più piccola.
upscale-large-same = Immagine grande: { $w } × { $h }. Ingrandisci la vista per elaborare un’area più piccola.
upscale-preview-center = { $tiles ->
    [one] Anteprima centro (1 tassello)
   *[other] Anteprima centro ({ $tiles } tasselli)
}
upscale-upscale-view = { $tiles ->
    [one] Ingrandisci vista (1 tassello)
   *[other] Ingrandisci vista ({ $tiles } tasselli)
}
upscale-full-image = { $tiles ->
    [one] Immagine intera (1 tassello)
   *[other] Immagine intera ({ $tiles } tasselli)
}
