# ADE remota: cofre de logins, MCP para qualquer agente e captcha com a pessoa

Desenho aprovado em conversa com o Ton em 20/11/2026. Este documento é a fonte do plano de implementação.

## 1. Intenção

O Ton quer que **qualquer agente** (Claude Code, Codex, T3 Code, o app do Claude no celular, agentes em outras máquinas) consiga usar **todas as funcionalidades da ADE**, de qualquer lugar. Quer também que os agentes:
- entrem nos sites com os **logins dele**, sem nunca ver a senha;
- não fiquem travados em captcha.

Hoje:
- o servidor MCP `ade-ags` (`src-tauri/src/ipc/mcp.rs`, cerca de 110 tools) só fala por stdio;
- o app só o inicia para as tabs que ele mesmo abre, presas a uma pasta (`McpContext::Cwd`) ou a uma tarefa da frota (`McpContext::Task`);
- a autorização do IPC (`ipc/authz.rs`) confia no PID do processo do outro lado do socket Unix, o que não existe para um cliente remoto.

## 2. Metas, não-metas e antimetas

**Metas**
1. **Cofre de logins:** logins por site, guardados só no chaveiro do SO, sem prazo. O agente pede "login do site X" e a ADE digita no navegador do agente; o agente só recebe `preenchido`.
2. **MCP remoto:** a mesma superfície de tools do `ade-ags`, servida por HTTP (MCP Streamable HTTP), para clientes pareados com chave própria e permissões por cliente.
3. **Acesso de qualquer lugar sem expor o Mac na internet:**
   - pela rede privada Tailscale, para o T3 Code, o Codex e o Claude Code em outras máquinas e no celular;
   - por um endereço público com OAuth só para o que precisa dele (o app e o site do Claude, que conectam a partir da nuvem da Anthropic).
4. **Captcha com a pessoa no meio:** a ADE detecta o captcha, pausa o agente, avisa o Ton na ADE e no celular, o Ton resolve com um toque e o agente retoma de onde parou.
5. **Central no celular:** uma página web protegida para aprovar ações perigosas, resolver captchas e cadastrar logins no cofre.

**Não-metas (agora)**
- TOTP e 2FA automáticos no cofre. O código de 2FA vai para a pessoa, como o captcha.
- Importar senhas do iCloud, do Chrome ou do 1Password.
- Manter a ADE acessível com o Mac dormindo ou desligado. O servidor responde `503 ADE offline`.
- Windows e Linux no MCP remoto. O desenho não impede, mas a primeira entrega é Mac.

**Antimetas (se acontecer, falhou mesmo funcionando)**
- **Resolver captcha sozinho**, seja pelo Jev, por outro modelo ou por um serviço terceirizado de resolução. Decisão do Ton e minha: o captcha prova que há uma pessoa, e burlá-lo arrisca bloquear as contas dele. O agente também não pode clicar dentro do widget do captcha.
- Qualquer caminho em que a senha do cofre chegue ao modelo: resultado de tool, captura de tela, `browser_eval`, console, rede, storage, transcript ou log.
- O Mac com porta aberta para a internet, ou o servidor escutando em `0.0.0.0`.
- Segredos na VPS. Ela só encaminha tráfego cifrado; chave, cofre e tokens ficam no chaveiro do Mac.
- Um cliente remoto ganhando mais poder que uma tab local do mesmo papel.

## 3. Restrições (AGENTS.md e decisões já tomadas)

- **Segredos só no keyring do SO.** Nada de senha ou token em arquivo, env, argv, log ou URL.
- **Nenhuma migração apaga dados.** Se precisar de tabela nova, a migração é aditiva.
- O identifier `com.luis.controlcode`, o updater e `~/.ags` não mudam.
- Mensagens de agentes remotos são **dados não confiáveis**, nunca instrução do usuário.
- **Só o usuário** libera orçamento, fecha agentes, aprova ações perigosas e faz purge da memória.
- Strings de UI nos 3 catálogos; docs e commits em PT-BR; a skill `ags-orchestrator` sobe de versão a cada tool nova.
- Dependências novas pedem cuidado. O `hyper` 1 e o `tokio` já estão no `Cargo.toml`. O servidor do Mac fala HTTP simples: para os clientes MCP do tailnet, o Tailscale já cifra o caminho; o HTTPS de navegador (necessário para passkey, Web Push e PWA) fica no Caddy da VPS.
- **O agente é tratado como possível adversário** (prompt injection de uma página, por exemplo). Toda blindagem do cofre parte disso.

## 4. Abordagens consideradas

| | Como | Troca | Decisão |
|---|---|---|---|
| **A** | Tailscale entre Mac, celular e VPS. A ADE serve MCP HTTP só na interface do Tailscale. A VPS dá o endereço público com HTTPS e repassa pelo Tailscale, só para o OAuth do Claude. | Exige Tailscale instalado. A internet não alcança o Mac diretamente. | **Escolhida pelo Ton** |
| B | Cloudflare Tunnel público para tudo, com login | Conexão mais fácil, mas a ADE fica exposta o tempo todo e depende só do login | Descartada |
| C | Só local (stdio e localhost) | Mais seguro, mas não atende o celular nem outras máquinas | Descartada como solução, mas o modo localhost existe dentro da A |

**A VPS (pergunta do Ton):** a ADE continua rodando no Mac, porque é lá que estão os terminais, o navegador e os arquivos. A VPS substitui o Tailscale Funnel como **porta pública**:
- `Caddy` com o domínio e HTTPS;
- repassa para o IP Tailscale do Mac;
- não guarda nada.

Se a VPS for invadida, o atacante ainda precisa de um token OAuth válido, que só a ADE emite.

## 5. O desenho

### 5.1 Cofre de logins (`src-tauri/src/vault/`)

**Armazenamento**
- Segue o padrão de `agent_secrets.rs`: um serviço do keyring separado por hash do diretório de dados (`ade-ags.vault.<hash>`).
- Uma entrada `index` guarda a lista **sem segredo**: `{id, origem, usuario, rotulo, criado, ultimo_uso, permissoes}`.
- Cada senha fica numa entrada própria do keyring, com chave `pw:<id>`.
- **Escolha minha:** índice no keyring, e não no `data.db`, para não mexer em schema e ficar igual ao `agent_secrets`.

**Origem**
- Cada login guarda a origem exata em que foi cadastrado (`https://conta.exemplo.com`).
- O preenchimento só acontece se a página atual tiver a **mesma origem**, ou um subdomínio do mesmo domínio registrável que o Ton aprovou ao cadastrar. Isso protege contra phishing: um site falso não recebe a senha.

**UI**
- Configurações → **Cofre**: lista, adicionar, editar usuário e rótulo, trocar senha, apagar.
- A senha **nunca é exibida**; só pode ser substituída. **Escolha minha:** sem botão "revelar" na primeira entrega.

**Cartão de cadastro**
- Reaproveita o cartão de senha do `secret_request`: site, usuário e senha.
- Abre quando um agente pede um login que não existe, ou pela Central no celular (5.4).

**Tools MCP novas**

| Tool | Faz | Devolve ao agente |
|---|---|---|
| `vault_list` | Lista os logins que o cliente pode usar | `{id, origem, usuario, rotulo}`, sem senha |
| `vault_request` | Pede ao Ton para cadastrar o login de uma origem (cartão na ADE e na Central) | `{id}` ou `recusado` |
| `browser_fill_login` | A ADE preenche usuário e senha nos campos da página atual do navegador do agente e, opcionalmente, envia o formulário | `{preenchido: true, enviado: bool}` ou erro de origem |
| `vault_run` | Igual ao `secret_run`: entrega a senha só no stdin de um executável | código de saída |

**Permissão de uso**
- O primeiro uso de cada login por cada cliente ou agente pede confirmação na ADE ou na Central.
- O cartão oferece "Sempre permitir para este agente". A permissão fica guardada no índice.

**Blindagem contra leitura da senha (a parte crítica)**
1. **Preenchimento pelo lado nativo e em página limpa.** A ADE digita a senha pelo CDP do CEF; o valor nunca passa pelo processo do agente nem pelo resultado da tool. Antes de preencher, se o agente usou `browser_eval`, `browser_mock` ou injetou script nessa página desde o carregamento, a ADE **recarrega a página** e só preenche na versão limpa. Isso impede um script plantado antes de ler o campo.
2. **Campo protegido.** Depois de preencher, a aba fica marcada como protegida até navegar para outra origem ou o campo sumir. Enquanto estiver protegida:
   - `browser_eval`, `browser_mock`, `browser_console`, `browser_storage` e `browser_network` (corpo das requisições) **recusam** com "aba com senha do cofre; peça ao usuário";
   - `browser_navigate` para `javascript:` e `data:` é recusado;
   - `browser_snapshot` e `browser_describe` mostram o valor de `input[type=password]` como `••••`;
   - `browser_type` não pode alterar o tipo do campo.
3. **Redação por conteúdo,** a partir da redação que já existe (`egressPolicy.redactForAgent`), sem criar uma paralela. Em qualquer resultado de tool de qualquer aba, se aparecer a senha exata de um login usado nesta sessão, ela é trocada por `[cofre]`. É a defesa em profundidade do item 2, que é o que realmente segura.
4. **Capturas de tela.** O navegador já mostra o campo de senha mascarado. Basta não haver nenhum "mostrar senha" acionado pela ADE.

### 5.2 MCP remoto (`src-tauri/src/remote/`)

**Servidor**
- MCP Streamable HTTP (`POST /mcp`, com SSE para respostas longas), usando o `hyper` 1 que já está no projeto.
- Escuta **só** em `127.0.0.1` e no IP Tailscale do Mac (`100.x`, detectado pelo `tailscale ip -4`; sem Tailscale, só localhost).
- Nasce **desligado**: Configurações → **Acesso remoto** → ligar.

**Reuso das tools**
- Hoje o `mcp::serve` roda no binário `ags`, não no app. O despacho é extraído para uma função que recebe `(contexto, mensagem JSON-RPC)` e um `send` dentro do processo do app. Esse `send` injeta a identidade do cliente no lugar do `ADE_TAB_ID` (`with_caller`). O stdio e o HTTP chamam a mesma função.
- Pedidos que dependem do frontend (`browser.run`, `ask`, `secret`) continuam indo para o frontend vivo, como hoje.
- As tools não mudam de comportamento. A única mudança de schema é o argumento opcional `project` (abaixo), só para o contexto remoto.

**Contexto novo** `McpContext::Remote { client: ClientId, cwd: Option<String> }`:
- A pasta vem do pareamento (pasta padrão) ou do argumento `project`, que só aceita pastas da **lista aprovada no pareamento**. Fora dela, a chamada é recusada.
- **Identidade:** um `Principal::Remote { client, preset }` novo em `ipc/authz.rs`. **Nunca** `Principal::Outside`, que hoje tem o acesso amplo da pessoa. Os poderes vêm do preset.
- **Canvas:** cada cliente pareado vira um nó "agente remoto" no canvas da pasta padrão. Ligar e desligar conversas e equipes é por corda, como já é para as tabs. As peer tools seguem a mesma autorização por canvas.
- **Navegador:** cada cliente tem um navegador próprio no motor CEF (`real_browser`), montado como view do nó remoto, com o dono `remote:<client>` no `hostFor` do frontend. O preenchimento do cofre e a transmissão ao vivo para a Central usam o CDP do lado Rust.

**Pareamento**
- Configurações → Acesso remoto → **Parear agente**: nome, pasta padrão, permissões, validade.
- Gera um token mostrado **uma vez**, com o trecho de configuração pronto para Claude Code (`claude mcp add --transport http ...`), Codex (`config.toml`) e T3 Code, e um QR para o celular.
- O token é guardado como **hash** no keyring. Cada cliente aparece numa lista com última conexão, origem (Tailscale ou público) e botão **Revogar**.

**Autorização**
- Cada requisição exige `Authorization: Bearer <token>`.
- **Dois listeners:** porta A para o tailnet (clientes pareados direto) e porta B só para a VPS. A porta B aceita conexão apenas do IP Tailscale da VPS, configurado no setup, e uma ACL do Tailscale libera a VPS só para a porta B do Mac. Nenhum cabeçalho decide a origem; quem decide é a porta e o IP de origem.
- O IPC interno não usa o PID do socket para o cliente remoto. O módulo `remote` fala com o app por dentro do processo, com a identidade do cliente. `ipc/authz.rs` ganha esse caminho, sem afrouxar o do socket.

**Permissões por cliente (presets)**

| Preset | Inclui |
|---|---|
| **Leitura** | listar e ler: tabs, chats, memória, designs, harness |
| **Navegador** | Leitura + `browser_*` + cofre (com a confirmação por login) |
| **Agentes** | Navegador + chat, delegar, abrir agentes e tabs (`OrchestrationPower::Spawn`) |
| **Tudo** | Agentes + git e escrita em terminal (`tab type`). Mesmo aqui, as ações perigosas pedem confirmação. |

**Ações perigosas sempre pedem confirmação do Ton** (ADE ou Central), seja qual for o preset:
- `git push`, merge e qualquer coisa em `dev` ou `master`;
- apagar arquivos ou andares;
- digitar num terminal que não foi o cliente que abriu;
- gastar orçamento acima do teto;
- `vault_run` e `secret_run`.

O cartão mostra o cliente, a tool e os argumentos.

**Limites**
- Taxa por cliente.
- Corpo máximo por requisição.
- Log de auditoria das chamadas: nome da tool, cliente e horário, **sem argumentos sensíveis**.

### 5.3 Endereço público para o Claude (VPS)

O app e o site do Claude exigem uma URL HTTPS pública e **OAuth 2.1** com registro dinâmico de cliente.

**A ADE implementa o servidor de autorização:**
- `/.well-known/oauth-protected-resource`;
- `/.well-known/oauth-authorization-server`;
- `/register`, `/authorize`, `/token`, com PKCE obrigatório.

**Consentimento:**
- `/authorize` mostra uma página simples: "O Claude quer acessar sua ADE com o preset X".
- O Ton digita o **código de 6 dígitos que a ADE mostra na tela** naquele momento. Assim, quem só tem a URL pública não consegue autorizar nada.
- O token emitido vira um cliente pareado como em 5.2, com a mesma lista e o mesmo botão de revogar.

**VPS**
- Tailscale e Caddy com o domínio do Ton.
- O Caddy repassa só `/mcp`, `/.well-known/*`, `/register`, `/authorize`, `/token` e `/central/*` para `http://<ip-tailscale-do-mac>:<porta>`.
- Um script e um `README` em `scripts/vps-gateway/` montam isso.
- **A VPS não guarda token nem segredo.**

**Na ADE,** as requisições que chegam pela VPS são marcadas como "públicas" e só servem clientes OAuth. Um token de pareamento direto, feito para o Tailscale, é recusado por esse caminho.

### 5.4 Captcha com a pessoa e a Central no celular

**Detecção (sem resolver)**
- Heurísticas no navegador do agente:
  - iframes de reCAPTCHA, hCaptcha e Turnstile;
  - página de desafio da Cloudflare;
  - o `waf_challenge_action` que já existe em `preview/proxy.rs`;
  - textos como "verifique que você é humano".
- O **Jev** pode ser usado para classificar casos duvidosos a partir da captura. O AGENTS.md permite o uso normal do Jev com saldo. **O Jev só diz "é captcha"; nunca interage com o desafio.**

**Pausa**
- Detectado o captcha, as tools `browser_*` dessa aba devolvem `{bloqueado: "captcha", handoff: <id>}`.
- Cliques do agente dentro do iframe do captcha são recusados.
- O agente chama `browser_wait_human(handoff)`, que espera sem polling, por evento, e devolve quando a página sai do desafio, ou com `expirado` depois de 15 minutos.

**Aviso**
- Cartão na ADE com a aba ao vivo, para o Ton resolver ali mesmo.
- Notificação no celular.
  - **Escolha minha:** Web Push pela Central, uma PWA instalável. Se o Web Push no iOS der trabalho demais, a alternativa é o `ntfy` na VPS.

**Central (`/central`, servida pela ADE e acessada só pelo domínio HTTPS da VPS)**
- Fica só no domínio da VPS porque passkey, Web Push e PWA exigem HTTPS de verdade; `http://100.x` não serve no navegador do celular.
- Login por **passkey** do Ton, cadastrada na primeira vez com o código de 6 dígitos da ADE.
- Telas:
  - **Pendências:** confirmações de ações perigosas e de uso do cofre;
  - **Captchas:** imagem ao vivo da aba e repasse dos toques e do teclado do Ton para o navegador, para resolver de qualquer lugar;
  - **Cofre:** cadastrar login (a senha vai direto para o keyring do Mac pelo canal cifrado);
  - **Clientes:** ver e revogar agentes pareados.

**Sessões persistentes**
- Conferir se o perfil do CEF já guarda os cookies entre reinícios. Se não guardar, passar a guardar por perfil de agente, para os captchas aparecerem menos.

## 6. Fases (para o plano e os subagentes)

| Fase | Entrega | Depende de |
|---|---|---|
| **F1 Cofre** | 5.1 completo: módulo, UI, tools, blindagem, testes | — |
| **F2 MCP HTTP + pareamento** | 5.2: servidor, despacho extraído, `McpContext::Remote`, presets, confirmações, UI de pareamento, trechos de configuração | — |
| **F3 Captcha e Central** | 5.4: detecção, handoff, `browser_wait_human`, Central PWA (pendências, captcha, cofre, clientes), notificação | F1 (cofre na Central), F2 (servidor HTTP) |
| **F4 OAuth + VPS** | 5.3: OAuth com PKCE e código de 6 dígitos, script `vps-gateway`, docs de conexão de cada agente | F2 |

F1 e F2 andam em paralelo. F3 e F4 vêm depois de F2. Cada fase é um PR para `dev`, revisado por mim antes de abrir.

**O que só o Ton pode fazer:**
- instalar o Tailscale no Mac, no celular e na VPS;
- apontar o domínio para a VPS;
- dar acesso à VPS (ou rodar o script);
- autorizar o primeiro pareamento.

## 7. Deixado para quem constrói

- Formato exato das mensagens de erro e dos textos de UI (PT-BR, EN e ES).
- Biblioteca de Web Push e de passkey (WebAuthn) do lado do servidor. Preferir uma pequena e auditada, e justificar no PR.
- Porta do servidor. Sugestão: `47820`, configurável.
- Heurísticas finas de detecção de captcha e do formulário de login (quais campos são usuário e senha).
- Organização interna dos módulos e testes, seguindo `docs/agentes/BACKEND.md` e `FRONTEND.md`.

## 8. Prova esperada por fase

- **F1:** teste que falha antes. Exemplos: `browser_eval` lendo `input[type=password]` numa aba protegida é recusado; preenchimento em origem diferente é recusado; a senha nunca aparece em nenhum resultado de tool (varredura nos testes).
- **F2:** testes de contrato. Exemplos: sem token dá 401; token revogado dá 401; o preset Leitura não lista nem chama `browser_type`; ação perigosa fica pendente até a confirmação; o servidor não escuta em `0.0.0.0`.
- **F3:** página de captcha de teste local que dispara a detecção. Clique do agente no iframe recusado; `browser_wait_human` retoma quando a página muda.
- **F4:** fluxo OAuth completo em teste. Sem o código de 6 dígitos, nada é emitido; o PKCE é exigido; um token de pareamento direto é recusado pelo caminho público.
