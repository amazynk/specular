# machine-drafted, needs native review
settings-ai-upscale = Agrandissement IA
settings-ai-upscale-help = Agrandit une photo ou corrige la compression à la demande via Agrandir l’image…, Convertir ou Exporter. Jamais automatique.
settings-ai-upscale-size = Modèle
settings-ai-upscale-size-help = 4× Nomos WebPhoto convient à la plupart des photos. Real-ESRGAN General v3 est compact et rapide ; 4× BHI DAT-2 préserve les textures naturelles les plus fines.
settings-ai-upscale-size-recommended = Par défaut
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Agrandissement IA
settings-convert-ai-upscale-help = Utiliser un modèle d’agrandissement d’IA locale installé au lieu du rééchantillonnage classique lors de l’agrandissement.
settings-convert-ai-upscale-model = Modèle d’agrandissement IA
settings-convert-ai-upscale-model-help = Identifiant du modèle d’agrandissement d’IA locale installé. Vide utilise le modèle principal installé.
convert-ai-upscale-classic = Classique
convert-ai-upscale-missing = Non installé (IA locale)
convert-ai-upscale-default = IA (par défaut)
palette-upscale = Agrandir l’image…
palette-upscale-help = Agrandit ou corrige cette image une fois avec l’IA locale, compare en direct et enregistre une copie.
upscale-title = Agrandissement IA
upscale-needs-model = Téléchargez d’abord Agrandissement IA dans Réglages › IA locale
upscale-open-settings = Ouvrir les réglages IA locale…
upscale-loading = Chargement de { $model }…
upscale-progress = Agrandissement avec { $model }… { $done } / { $total }
upscale-saving = Enregistrement de la copie…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Échec de l’agrandissement : { $reason }
upscale-before-after = Avant / Après
upscale-split = Scinder
upscale-original = Original
upscale-upscaled = Agrandie
upscale-save = Enregistrer une copie…
upscale-save-title = Enregistrer la copie agrandie
upscale-saved = { $file } enregistré
upscale-save-failed = Impossible d’enregistrer la copie agrandie : { $reason }
upscale-stop = Arrêter
upscale-retry = Réessayer
upscale-done = Terminé
ai-network-off-title = Réseau désactivé
ai-network-off-state = Hors ligne
ai-open-privacy = Ouvrir Confidentialité…
upscale-progress-eta = Agrandissement avec { $model }… { $done } / { $total } · il reste environ { $time }
upscale-large-scaled = Grande image : { $sw } × { $sh } → { $w } × { $h }. Zoomez pour agrandir une zone plus petite.
upscale-large-same = Grande image : { $w } × { $h }. Zoomez pour agrandir une zone plus petite.
upscale-preview-center = { $tiles ->
    [one] Aperçu du centre (1 tuile)
   *[other] Aperçu du centre ({ $tiles } tuiles)
}
upscale-upscale-view = { $tiles ->
    [one] Agrandir la vue (1 tuile)
   *[other] Agrandir la vue ({ $tiles } tuiles)
}
upscale-full-image = { $tiles ->
    [one] Image entière (1 tuile)
   *[other] Image entière ({ $tiles } tuiles)
}
