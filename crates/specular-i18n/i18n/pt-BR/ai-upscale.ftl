# machine-drafted, needs native review
settings-ai-upscale = Ampliação com IA
settings-ai-upscale-help = Amplia uma foto ou repara compressão sob demanda via Ampliar imagem…, Converter ou Exportar. Nunca roda automaticamente.
settings-ai-upscale-size = Modelo
settings-ai-upscale-size-help = 4× Nomos WebPhoto funciona bem na maioria das fotos. Real-ESRGAN General v3 é pequeno e rápido; 4× BHI DAT-2 preserva a textura natural mais fina.
settings-ai-upscale-size-recommended = Padrão
settings-ai-upscale-size-small = Real-ESRGAN General v3
settings-ai-upscale-size-standard = 4× Nomos WebPhoto (RealPLKSR)
settings-ai-upscale-size-large = 4× BHI DAT-2
settings-convert-ai-upscale = Ampliação com IA
settings-convert-ai-upscale-help = Usar um modelo de ampliação de IA local instalado em vez da reamostragem clássica ao ampliar imagens.
settings-convert-ai-upscale-model = Modelo de ampliação com IA
settings-convert-ai-upscale-model-help = Identificador do modelo de ampliação de IA local instalado. Vazio usa o modelo principal instalado.
convert-ai-upscale-classic = Clássica
convert-ai-upscale-missing = Não instalado (IA local)
convert-ai-upscale-default = IA (padrão)
palette-upscale = Ampliar imagem…
palette-upscale-help = Amplia ou repara esta imagem uma vez com IA local, compara ao vivo e salva uma cópia.
upscale-title = Ampliação com IA
upscale-needs-model = Baixe primeiro Ampliação com IA em Configurações › IA local
upscale-open-settings = Abrir configurações de IA local…
upscale-loading = Carregando { $model }…
upscale-progress = Ampliando com { $model }… { $done } / { $total }
upscale-saving = Salvando cópia…
upscale-ready-scaled = { $model } · { $sw } × { $sh } → { $w } × { $h } · { $seconds } s ({ $engine })
upscale-ready-same = { $model } · { $w } × { $h } · { $seconds } s ({ $engine })
upscale-failed = Falha ao ampliar: { $reason }
upscale-before-after = Antes / Depois
upscale-split = Dividir
upscale-original = Original
upscale-upscaled = Ampliada
upscale-save = Salvar cópia…
upscale-save-title = Salvar cópia ampliada
upscale-saved = Salvo { $file }
upscale-save-failed = Não foi possível salvar a cópia ampliada: { $reason }
upscale-stop = Parar
upscale-retry = Tentar novamente
upscale-done = Concluído
ai-network-off-title = A rede está desligada
ai-network-off-state = Sem rede
ai-open-privacy = Abrir Privacidade…
upscale-progress-eta = Ampliando com { $model }… { $done } / { $total } · faltam cerca de { $time }
upscale-large-scaled = Imagem grande: { $sw } × { $sh } → { $w } × { $h }. Aproxime para ampliar uma área menor.
upscale-large-same = Imagem grande: { $w } × { $h }. Aproxime para ampliar uma área menor.
upscale-preview-center = { $tiles ->
    [one] Visualizar centro (1 bloco)
   *[other] Visualizar centro ({ $tiles } blocos)
}
upscale-upscale-view = { $tiles ->
    [one] Ampliar vista (1 bloco)
   *[other] Ampliar vista ({ $tiles } blocos)
}
upscale-full-image = { $tiles ->
    [one] Imagem inteira (1 bloco)
   *[other] Imagem inteira ({ $tiles } blocos)
}
