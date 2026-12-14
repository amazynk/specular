# machine-drafted, needs native review
settings-ai-upscale = Ampliación con IA
settings-ai-upscale-help = Amplía una foto o repara compresión bajo demanda con Ampliar imagen…, Convertir o Exportar. Nunca corre automáticamente.
settings-ai-upscale-size = Modelo
settings-ai-upscale-size-help = 4× Nomos WebPhoto sirve para la mayoría de fotos. Real-ESRGAN General v3 es pequeño y rápido; 4× BHI DAT-2 conserva la textura natural más fina.
settings-ai-upscale-size-recommended = Predeterminado
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Ampliación con IA
settings-convert-ai-upscale-help = Usar un modelo de ampliación de IA local instalado en lugar del remuestreo clásico al ampliar imágenes.
settings-convert-ai-upscale-model = Modelo de ampliación con IA
settings-convert-ai-upscale-model-help = Identificador del modelo de ampliación de IA local instalado. Vacío usa el modelo principal instalado.
convert-ai-upscale-classic = Clásico
convert-ai-upscale-missing = No instalado (IA local)
convert-ai-upscale-default = IA (predeterminado)
palette-upscale = Ampliar imagen…
palette-upscale-help = Amplía o repara esta imagen una vez con IA local, compárala en vivo y guarda una copia.
upscale-title = Ampliación con IA
upscale-needs-model = Descarga primero Ampliación con IA en Ajustes › IA local
upscale-open-settings = Abrir ajustes de IA local…
upscale-loading = Cargando { $model }…
upscale-progress = Ampliando con { $model }… { $done } / { $total }
upscale-saving = Guardando copia…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Error al ampliar: { $reason }
upscale-before-after = Antes / Después
upscale-split = Dividir
upscale-original = Original
upscale-upscaled = Ampliada
upscale-save = Guardar copia…
upscale-save-title = Guardar copia ampliada
upscale-saved = Guardado { $file }
upscale-save-failed = No se pudo guardar la copia ampliada: { $reason }
upscale-stop = Detener
upscale-retry = Reintentar
upscale-done = Listo
ai-network-off-title = La red está desactivada
ai-network-off-state = Sin red
ai-open-privacy = Abrir Privacidad…
upscale-progress-eta = Ampliando con { $model }… { $done } / { $total } · quedan unos { $time }
upscale-large-scaled = Imagen grande: { $sw } × { $sh } → { $w } × { $h }. Acerca para ampliar un área menor.
upscale-large-same = Imagen grande: { $w } × { $h }. Acerca para ampliar un área menor.
upscale-preview-center = { $tiles ->
    [one] Vista previa del centro (1 bloque)
   *[other] Vista previa del centro ({ $tiles } bloques)
}
upscale-upscale-view = { $tiles ->
    [one] Ampliar vista (1 bloque)
   *[other] Ampliar vista ({ $tiles } bloques)
}
upscale-full-image = { $tiles ->
    [one] Imagen completa (1 bloque)
   *[other] Imagen completa ({ $tiles } bloques)
}
