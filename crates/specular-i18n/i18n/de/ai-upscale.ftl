# machine-drafted, needs native review
settings-ai-upscale = KI-Hochskalierung
settings-ai-upscale-help = Vergrößert Fotos oder repariert Kompression auf Anfrage über „Bild hochskalieren…“, Konvertieren oder Export. Läuft nie automatisch.
settings-ai-upscale-size = Modell
settings-ai-upscale-size-help = 4× Nomos WebPhoto eignet sich für die meisten Fotos. Real-ESRGAN General v3 ist klein und schnell; 4× BHI DAT-2 erhält feinste natürliche Strukturen.
settings-ai-upscale-size-recommended = Standard
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = KI-Hochskalierung
settings-convert-ai-upscale-help = Verwendet beim Vergrößern von Bildern ein installiertes lokales KI-Modell statt klassischer Skalierung.
settings-convert-ai-upscale-model = KI-Hochskalierungsmodell
settings-convert-ai-upscale-model-help = Kennung des installierten lokalen KI-Hochskalierungsmodells. Leer nutzt das primär installierte Modell.
convert-ai-upscale-classic = Klassisch
convert-ai-upscale-missing = Nicht installiert (Lokale KI)
convert-ai-upscale-default = KI (Standard)
palette-upscale = Bild hochskalieren…
palette-upscale-help = Vergrößert oder repariert dieses Bild einmalig mit Lokaler KI, zeigt eine Live-Vorschau und speichert eine Kopie.
upscale-title = KI-Hochskalierung
upscale-needs-model = Laden Sie zuerst KI-Hochskalierung unter Einstellungen › Lokale KI herunter
upscale-open-settings = Einstellungen für Lokale KI öffnen…
upscale-loading = { $model } wird geladen…
upscale-progress = Hochskalierung mit { $model }… { $done } / { $total }
upscale-saving = Kopie wird gespeichert…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Hochskalierung fehlgeschlagen: { $reason }
upscale-before-after = Vorher / Nachher
upscale-split = Teilen
upscale-original = Original
upscale-upscaled = Hochskaliert
upscale-save = Kopie speichern…
upscale-save-title = Hochskalierte Kopie speichern
upscale-saved = { $file } gespeichert
upscale-save-failed = Hochskalierte Kopie konnte nicht gespeichert werden: { $reason }
upscale-stop = Stopp
upscale-retry = Erneut versuchen
upscale-done = Fertig
ai-network-off-title = Netzwerk ist aus
ai-network-off-state = Netzwerk aus
ai-open-privacy = Datenschutz öffnen…
upscale-progress-eta = Hochskalierung mit { $model }… { $done } / { $total } · noch etwa { $time }
upscale-large-scaled = Großes Bild: { $sw } × { $sh } → { $w } × { $h }. Zum Hochskalieren eines kleineren Bereichs hineinzoomen.
upscale-large-same = Großes Bild: { $w } × { $h }. Zum Hochskalieren eines kleineren Bereichs hineinzoomen.
upscale-preview-center = { $tiles ->
    [one] Mitte vorschauen (1 Kachel)
   *[other] Mitte vorschauen ({ $tiles } Kacheln)
}
upscale-upscale-view = { $tiles ->
    [one] Ansicht hochskalieren (1 Kachel)
   *[other] Ansicht hochskalieren ({ $tiles } Kacheln)
}
upscale-full-image = { $tiles ->
    [one] Ganzes Bild (1 Kachel)
   *[other] Ganzes Bild ({ $tiles } Kacheln)
}
