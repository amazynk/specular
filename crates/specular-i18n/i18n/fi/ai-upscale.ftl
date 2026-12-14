# machine-drafted, needs native review
settings-ai-upscale = Tekoälysuurennus
settings-ai-upscale-help = Suurenna kuva tai korjaa pakkausvirheitä tarvittaessa toiminnoilla Suurenna kuva…, Muunna tai Vie. Ei suoriudu automaattisesti.
settings-ai-upscale-size = Malli
settings-ai-upscale-size-help = 4× Nomos WebPhoto sopii useimpiin valokuviin. Real-ESRGAN General v3 on pieni ja nopea; 4× BHI DAT-2 säilyttää hienoimman luonnollisen tekstuurin.
settings-ai-upscale-size-recommended = Oletus
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Tekoälysuurennus
settings-convert-ai-upscale-help = Käytä asennettua paikallista tekoälysuurennusmallia perinteisen skaalauksen sijaan kuvia suurennettaessa.
settings-convert-ai-upscale-model = Tekoälysuurennusmalli
settings-convert-ai-upscale-model-help = Asennetun paikallisen tekoälysuurennusmallin tunniste. Tyhjä käyttää ensisijaista asennettua mallia.
convert-ai-upscale-classic = Perinteinen
convert-ai-upscale-missing = Ei asennettu (Paikallinen tekoäly)
convert-ai-upscale-default = Tekoäly (oletus)
palette-upscale = Suurenna kuva…
palette-upscale-help = Suurenna tai korjaa tämä kuva kerran paikallisella tekoälyllä, vertaa suoraan ja tallenna kopio.
upscale-title = Tekoälysuurennus
upscale-needs-model = Lataa Tekoälysuurennus ensin kohdasta Asetukset › Paikallinen tekoäly
upscale-open-settings = Avaa Paikallisen tekoälyn asetukset…
upscale-loading = Ladataan mallia { $model }…
upscale-progress = Suurennetaan mallilla { $model }… { $done } / { $total }
upscale-saving = Tallennetaan kopiota…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Suurennus epäonnistui: { $reason }
upscale-before-after = Ennen / Jälkeen
upscale-split = Jaa näkymä
upscale-original = Alkuperäinen
upscale-upscaled = Suurennettu
upscale-save = Tallenna kopio…
upscale-save-title = Tallenna suurennettu kopio
upscale-saved = Tallennettiin { $file }
upscale-save-failed = Suurennettua kopiota ei voitu tallentaa: { $reason }
upscale-stop = Pysäytä
upscale-retry = Yritä uudelleen
upscale-done = Valmis
ai-network-off-title = Verkko on pois päältä
ai-network-off-state = Verkko pois
ai-open-privacy = Avaa Tietosuoja…
upscale-progress-eta = Suurennetaan mallilla { $model }… { $done } / { $total } · noin { $time } jäljellä
upscale-large-scaled = Suuri kuva: { $sw } × { $sh } → { $w } × { $h }. Lähennä suurentaaksesi pienemmän alueen.
upscale-large-same = Suuri kuva: { $w } × { $h }. Lähennä suurentaaksesi pienemmän alueen.
upscale-preview-center = { $tiles ->
    [one] Esikatsele keskiosa (1 ruutu)
   *[other] Esikatsele keskiosa ({ $tiles } ruutua)
}
upscale-upscale-view = { $tiles ->
    [one] Suurenna näkymä (1 ruutu)
   *[other] Suurenna näkymä ({ $tiles } ruutua)
}
upscale-full-image = { $tiles ->
    [one] Koko kuva (1 ruutu)
   *[other] Koko kuva ({ $tiles } ruutua)
}
