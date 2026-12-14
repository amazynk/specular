# machine-drafted, needs native review
settings-ai-upscale = Powiększanie SI
settings-ai-upscale-help = Powiększa zdjęcie lub naprawia kompresję na żądanie przez Powiększ obraz…, Konwersję lub Eksport. Nigdy automatycznie.
settings-ai-upscale-size = Model
settings-ai-upscale-size-help = 4× Nomos WebPhoto sprawdza się w większości zdjęć. Real-ESRGAN General v3 jest mały i szybki; 4× BHI DAT-2 zachowuje najdrobniejszą naturalną fakturę.
settings-ai-upscale-size-recommended = Domyślny
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Powiększanie SI
settings-convert-ai-upscale-help = Używaj zainstalowanego lokalnego modelu powiększania SI zamiast klasycznego przeskalowania przy powiększaniu obrazów.
settings-convert-ai-upscale-model = Model powiększania SI
settings-convert-ai-upscale-model-help = Identyfikator zainstalowanego lokalnego modelu powiększania SI. Puste używa głównego zainstalowanego modelu.
convert-ai-upscale-classic = Klasyczne
convert-ai-upscale-missing = Niezainstalowany (Lokalna SI)
convert-ai-upscale-default = SI (domyślny)
palette-upscale = Powiększ obraz…
palette-upscale-help = Jednorazowo powiększa lub naprawia ten obraz za pomocą Lokalnej SI, porównuje na żywo i zapisuje kopię.
upscale-title = Powiększanie SI
upscale-needs-model = Najpierw pobierz Powiększanie SI w Ustawienia › Lokalna SI
upscale-open-settings = Otwórz ustawienia Lokalnej SI…
upscale-loading = Wczytywanie { $model }…
upscale-progress = Powiększanie za pomocą { $model }… { $done } / { $total }
upscale-saving = Zapisywanie kopii…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Nie udało się powiększyć: { $reason }
upscale-before-after = Przed / Po
upscale-split = Podziel
upscale-original = Oryginał
upscale-upscaled = Powiększone
upscale-save = Zapisz kopię…
upscale-save-title = Zapisz powiększoną kopię
upscale-saved = Zapisano { $file }
upscale-save-failed = Nie można zapisać powiększonej kopii: { $reason }
upscale-stop = Zatrzymaj
upscale-retry = Spróbuj ponownie
upscale-done = Gotowe
ai-network-off-title = Sieć jest wyłączona
ai-network-off-state = Sieć wył.
ai-open-privacy = Otwórz Prywatność…
upscale-progress-eta = Powiększanie za pomocą { $model }… { $done } / { $total } · zostało około { $time }
upscale-large-scaled = Duży obraz: { $sw } × { $sh } → { $w } × { $h }. Przybliż, aby powiększyć mniejszy obszar.
upscale-large-same = Duży obraz: { $w } × { $h }. Przybliż, aby powiększyć mniejszy obszar.
upscale-preview-center = { $tiles ->
    [one] Podgląd środka (1 kafelek)
    [few] Podgląd środka ({ $tiles } kafelki)
    [many] Podgląd środka ({ $tiles } kafelków)
   *[other] Podgląd środka ({ $tiles } kafelka)
}
upscale-upscale-view = { $tiles ->
    [one] Powiększ widok (1 kafelek)
    [few] Powiększ widok ({ $tiles } kafelki)
    [many] Powiększ widok ({ $tiles } kafelków)
   *[other] Powiększ widok ({ $tiles } kafelka)
}
upscale-full-image = { $tiles ->
    [one] Cały obraz (1 kafelek)
    [few] Cały obraz ({ $tiles } kafelki)
    [many] Cały obraz ({ $tiles } kafelków)
   *[other] Cały obraz ({ $tiles } kafelka)
}
