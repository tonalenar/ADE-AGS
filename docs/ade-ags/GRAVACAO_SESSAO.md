# Gravação de sessões visuais

A ADE grava uma sequência local de capturas de tela com timestamps. O nome do recurso é **gravação de sessão visual** (screen recording); o artefato é uma sequência de quadros PNG, não um vídeo MP4.

## Superfícies

| Superfície | Captura | Como iniciar |
|---|---|---|
| iPhone/iPad físico | Captura já usada pelo espelhamento/CoreDevice | Botão no painel do aparelho ou `screen_recording_start` |
| Simulador iOS | Captura do Xcode (`simctl`) | Botão na barra do simulador ou tool de gravação |
| Android/emulador | Captura via ADB | Botão no nó Android ou tool de gravação |
| Navegador ADE | Captura do navegador gerenciado ou do Chrome nativo | Botão da barra ou `browser_record` |
| Desktop macOS | `screencapture` da tela principal | `screen_recording_start` com `surface=desktop`, após consentimento |

A sessão de navegador só gera quadros quando a vista está ativa e a janela da ADE está visível. Ao trocar de aba, os quadros pausam; o timestamp continua marcando o tempo total da sessão.

## Limites e arquivos

- Um gravador ativo por instância da ADE.
- Intervalo padrão de 500 ms (2 quadros/s); mínimo de 250 ms e máximo de 5 s. Isso não garante a taxa solicitada: cada adaptador pode capturar mais devagar.
- No máximo 180 s, 600 quadros e 128 MB por sessão; cada quadro tem limite de 16 MB. Três falhas seguidas encerram uma captura nativa.
- Os quadros ficam em `~/.ags/recordings/<id>/frames/`. `manifest.ndjson` registra a superfície, o alvo, o índice e o timestamp de cada quadro; `summary.json` fecha a sessão.
- O gravador não envia quadros automaticamente. Se um agente abrir um PNG e pedir interpretação visual, valem as regras de dados do provedor desse agente.
- Sessões encerradas ficam no disco; a ADE não apaga capturas automaticamente.

## Controles

Na interface, o botão circular de gravação inicia ou encerra a sessão daquela superfície. O botão fica vermelho durante a captura; ao parar, a notificação informa quantos quadros foram salvos e o caminho do manifesto.

No terminal:

```bash
ags recording start --surface ios --target "iPhone de tonz1n" --interval-ms 500
ags recording status
ags recording stop
```

As superfícies iOS, Android e desktop também estão disponíveis nas tools MCP `screen_recording_start`, `screen_recording_status` e `screen_recording_stop`. O agente só pode escolher aparelhos que já alcança pelas regras de `ags device list`; tarefas da frota não recebem essas tools. A gravação do desktop confere a permissão nativa do macOS e pede consentimento antes de capturar.

Para o navegador do agente, chame `browser_record` com `action=start`, acompanhe com `status` e encerre com `stop`. O resultado final traz o caminho do manifesto para que o agente leia os metadados e abra quadros selecionados.

## Uso para análise

Os timestamps permitem relacionar quadros com ações, logs ou um vídeo fornecido pelo usuário. Para movimento rápido, escolha `interval_ms=250`; ainda assim, a sequência não substitui uma gravação contínua a 60 fps e pode não conter todos os estados intermediários. Use o manifesto para localizar os quadros relevantes em vez de abrir a sequência inteira.
