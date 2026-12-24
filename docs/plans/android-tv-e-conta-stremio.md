# Android TV e conta Stremio completa: plano

**Situação:** aprovado pelo dono em 2026-12-24. As decisões valem como estão nos ADRs
0056 a 0061 e o trabalho, como está nas issues do mapa
[#544](https://github.com/MenotiFilho/streamingapp/issues/544), em inglês como o resto
do repositório. Este texto é o resumo em português; onde divergirem, valem eles.
**Fatos e fontes:** [android-tv-facts.md](../research/android-tv-facts.md) e
[stremio-account-api.md](../research/stremio-account-api.md) (§9).

## 1. Resumo

- **Cada TV roda o seu próprio Host.** O modo Só Reprodutor é o Host sem a
  interface de navegação: o celular abre a página que a TV serve, como já faz com
  o PC. O PC não precisa estar ligado.
- **No Android o vídeo é do Media3 (ExoPlayer), não do mpv.** É o caminho que
  mantém HDR e decodificação por hardware nesses aparelhos.
- **O Modo Completo reaproveita a interface da janela** dentro de um WebView.
- **A conta Stremio é o que liga um Host ao outro:** entra por QR Code, traz os
  Addons e mantém Library e progresso iguais.
- **O primeiro passo no Android é um teste num stick de 1 GB.** Se ele falhar, o
  plano muda antes de haver código para jogar fora.

**Alvo:** Fire OS 6 ou mais novo e Android TV / Google TV a partir do Android 7.1,
em 32 e 64 bits. **Fora:** Vega OS (não roda APK), o Fire TV Stick de 2ª geração
(Android 5.1) e skip gaps (o Stremio só libera para contas pagas).

## 2. Arquitetura

```
 Celular / tablet / PC (Remote no navegador)
        │  WebSocket na rede local, como hoje
        ▼
 ┌─ Aparelho Android ─────────────────────────────────┐
 │ App Android (Kotlin)                               │
 │   Só Reprodutor: telas nativas simples, sem WebView│
 │   Completo: a interface da janela, num WebView     │
 │   Vídeo: Media3 num SurfaceView                    │
 │        │ JNI: Actions e Snapshots em JSON          │
 │ Host (Rust): host-core, addon, sqlite, wire        │
 │ Torrent engine (Go), iniciado só quando preciso    │
 └────────────────────────────────────────────────────┘
        │ HTTPS
        ▼
 Addons, TMDB, conta Stremio
```

No Só Reprodutor a TV ainda lê catálogos e Streams quando o Remote pede, porque é
o Host quem fala com os Addons. São respostas em texto. Os pôsteres vão da
internet direto para o celular e nunca passam pela TV.

### O que muda no código

| Parte | Tipo | Mudança |
|---|---|---|
| `host-core` | Host | Conta (link, Addons, Library), o que o Player sabe fazer, padrões por aparelho |
| `host-addon` | Host | Novas chamadas ao Stremio; TLS sem OpenSSL no Android |
| Novo crate de execução | Host | Relógio, fila de fundo, sync e início da rede saem do `src-tauri`, para os dois apps usarem o mesmo |
| Janela e Remote | Host | Telas de conta, Addons e Library |
| `crates/host-android` | Android | Ponte JNI e o `Player` que fala com o Media3 |
| `android/` | Android | App Kotlin: telas, vídeo, controle físico, ciclo de vida |
| Torrent engine | Android | Build para ARM; o de 32 bits precisa do NDK |

## 3. Decisões

| Aqui | ADR |
|---|---|
| D1, D4 | [0056](../adr/0056-each-tv-is-a-host-of-its-own.md) |
| D2, D3 | [0057](../adr/0057-on-android-the-player-is-media3.md) |
| D5, D6 | [0058](../adr/0058-the-android-app-is-a-shell-over-the-same-host.md) |
| D7, D11 | [0059](../adr/0059-signing-in-to-stremio-by-code.md) |
| D8 | [0060](../adr/0060-addons-are-kept-in-step-with-the-account.md) |
| D9, D9a, D10 | [0061](../adr/0061-the-library-is-written-to-the-account.md) |

### Android

**D1. A TV é um Host, não uma tela de outro Host.** A alternativa era o stick só
tocar o que o Host do PC manda. Ela exige o PC ligado e um segundo protocolo, e
contraria "o Host é dono do estado". O custo da escolhida é que cada aparelho tem
sua própria configuração, e a Parte 2 é o que reduz isso.

**D2. Media3 como Player no Android.** Revê o ADR-0003 e o ADR-0007 só nesta
plataforma, pelo mesmo motivo que os criou: HDR. O manual do mpv diz que, no
Android, ou ele entrega o vídeo direto à tela e perde as legendas, ou o desenha
pela GPU e reduz 10 bits para 8.

| | Media3 |
|---|---|
| Mantém | Reproduzir, avançar, faixas de áudio e legenda, velocidade, volume, HDR, taxa de quadros da TV |
| Perde | Autocrop e a prévia ao arrastar a barra |
| Pode ficar pior | Legendas ASS muito estilizadas |
| A verificar | Atraso de legenda, capítulos do arquivo, Crop e Aspect manuais, DTS e TrueHD |

**D3. O Player diz o que sabe fazer.** Um campo novo no Snapshot lista os controles
disponíveis, e a janela e o Remote escondem os outros. Sem isso o Remote mostraria
botões que a TV recusa.

**D4. O modo é uma preferência do Host daquela TV.** Dá para trocar pela TV ou pelo
Remote, sem reiniciar. Na primeira abertura a TV pergunta, e sugere Só Reprodutor
em aparelhos com menos de 2 GB de RAM. Nesse modo o WebView nem é criado.

**D5. Limites menores no Android.** O Stream buffer padrão de hoje é 512 MB, metade
da memória de um stick de 1 GB, e o Torrent cache é 2 GB, num aparelho de 8 GB.
Propostas iniciais, a ajustar no teste:

| | 1 GB de RAM | 2 GB ou mais |
|---|---|---|
| Stream buffer | 64 MB | 128 MB |
| Torrent cache | 256 MB | 512 MB |

O aparelho também impõe um teto. A leitura antecipada de Títulos para durante a
reprodução.

**D6. Distribuição por APK no GitHub Releases,** junto do Flatpak e do instalador do
Windows, sem usar serviços do Google. A verificação de desenvolvedor do Google
ainda não alcança APK instalado à mão em TV, mas se amplia em 2027. Antes disso
convém registrar o app; há conta gratuita para até 50 aparelhos.

### Conta Stremio

**D7. Entrar por QR Code ou código, com senha como reserva.** Todo cliente mostra o
código e o link do próprio Stremio, e a pessoa aprova no celular. No Remote, um
botão abre a página direto.

- O Host pergunta ao Stremio a cada 3 s, por até 5 minutos. O limite é nosso: o
  Stremio dá a mesma resposta para "ainda não aprovado" e "expirado".
- Quem tem o código pode pegar a chave da conta, mesmo depois de ela já ter sido
  entregue (verificado). Ele vai só para o cliente que pediu, nunca para o Snapshot
  nem para o log, e some da tela ao ser aprovado.

**D8. Addons nos dois sentidos, só com permissão.** Hoje o endereço de um Addon
nunca sai do Host, porque costuma levar a chave de um serviço pago (ADR-0009).
Sincronizar significa enviá-lo ao Stremio, então:

- É uma opção separada do login. Para quem já está conectado começa desligada.
- Num Host sem Addons, conectar traz os da conta sem mais perguntas.
- Num Host que já tem Addons, ele mostra o que vai entrar e o que vai subir, e
  oferece **Juntar** ou **Usar os da conta**.

Depois disso, o Host guarda a lista da última sincronização e compara os dois lados
com ela. Assim distingue "adicionado aqui" de "removido lá":

| Situação | O que acontece |
|---|---|
| Adicionado ou removido em um lado | Vale também no outro |
| Ordem mudada só em um lado | Vale essa ordem |
| Ordem mudada nos dois | Vale a da conta |
| Leitura da conta falhou ou veio vazia | Nada é enviado nem removido |
| Desativado no Host | Só naquele Host; continua na conta |
| Protegido pelo Stremio (como o Cinemeta) e removido aqui | Fica desativado no Host, continua na conta |
| Dois com o mesmo id de manifesto | O Host usa o primeiro e avisa; os dois ficam na conta |
| Addon que só roda em outro computador | Continua na conta, não entra no Host |

O Stremio não tem escrita condicional. O Host relê a lista logo antes de gravar, o
que reduz mas não elimina o risco de dois aparelhos mudarem no mesmo instante.

**D9. Library: salvar e remover direto na conta.** A conta continua sendo a dona da
Library (ADR-0029), sem cópia local. Sem internet, o botão falha e diz por quê, em
vez de prometer para depois.

- O Host relê o item antes de gravar e devolve o documento inteiro, sem perder
  campos que não conhece.
- Se a conta já tem o Título, o Host usa aquele item, com o id que ele tiver. Há
  contas com itens guardados pelo id do TMDB, e hoje o Host se recusa a gravar neles
  (ADR-0016).
- Um item novo é criado com o id do IMDb. Sem esse id nem um de Addon, o Título não
  pode ser salvo, e o botão explica.
- Um Título guardado com dois ids é removido nos dois.

**D9a. Antes disso, corrigir dois erros de hoje.** Foram lidos no código, não
reproduzidos no app:

- **Assistir salva na Library.** Ao enviar o progresso de um Título que não está na
  conta, o Host cria o item como salvo. O app oficial o cria como não salvo
  (`removed` e `temp` ligados), e ele aparece só em Continue watching.
- **Assistir pode duplicar.** Se o Título está na conta com id do TMDB, o Host procura
  só pelo do IMDb, não acha e cria um segundo item.

**D10. Progresso: puxar também ao voltar para o app e ao abrir um Título.** Hoje o
Host só puxa ao iniciar. Com uma TV e um PC, isso mostraria a posição antiga.

**D11. Perfil: mostrar, não trocar.** Settings mostra nome, avatar e qual perfil da
conta está em uso, sem colocar o e-mail no Snapshot. Trocar de perfil dentro do
Host fica fora: o Watch progress é um só, e misturaria o de pessoas diferentes. As
preferências de áudio e legenda do Stremio não entram, porque ele não as guarda na
conta.

## 4. A experiência na TV

**Primeira vez, no Só Reprodutor**

1. A TV mostra um QR Code grande, o endereço e o código de pareamento.
2. No celular, a página abre já com o código e a pessoa toca em Pair.
3. A página pede a chave do TMDB (hoje obrigatória) e oferece conectar o Stremio.
4. Aprovada a conta, os Addons aparecem. Nada foi digitado na TV.

**Parada.** Fundo preto, nome da TV, QR Code e "Pronto para reproduzir". Depois de 1
minuto o conteúdo escurece e muda de lugar aos poucos. O app não segura a tela
acesa, então o protetor de tela da TV entra normalmente.

**Tocando.** Só o vídeo. O controle físico faz:

| Botão | Ação |
|---|---|
| OK ou Play/Pause | Pausa ou retoma, e mostra a barra |
| Esquerda / Direita | Volta ou avança; segurar acelera |
| Cima / Baixo | Abre áudio e legendas |
| Voltar | Fecha o painel; sem painel, pede para confirmar a saída |

Com o episódio no fim, a contagem do Autoplay e o "Still watching?" aparecem também
na TV, porque sem o celular por perto alguém precisa poder responder.

**Limite conhecido.** Com a TV em repouso, o Remote não consegue abrir o app sozinho
no Android 10 ou mais novo. É preciso abri-lo pelo controle. No Fire OS 7,
que é Android 9, essa regra não existe, e o teste vai dizer se funciona.

## 5. Plano

As duas trilhas podem andar em paralelo; a A2 só fica prática de usar com H1 e H2
prontas. Tamanho: P, M ou G, relativo às levas
anteriores.

### Host (vale para PC, Remote e TV)

| Etapa | Entrega | Pronto quando | Tam. |
|---|---|---|---|
| **H0** | Corrigir o envio de progresso (D9a) | Assistir não muda o que está salvo na Library nem cria um segundo item | P |
| **H1** | Entrar por QR Code e código (D7) | Janela e Remote conectam sem senha; expirar e cancelar têm mensagem | M |
| **H2** | Trazer e sincronizar Addons (D8) | Cada linha da tabela de D8 tem teste; nenhum endereço em Snapshot ou log | G |
| **H3** | Salvar e remover da Library; puxar progresso (D9, D10) | O que muda aqui aparece no Stremio, e o contrário | M |
| **H4** | Conta e perfil em Settings (D11) | Nome, avatar e perfil na janela e no Remote | P |

### Android

| Etapa | Entrega | Pronto quando | Tam. |
|---|---|---|---|
| **A0** | Teste descartável num stick de 1 GB: Host, rede e Media3 juntos | As metas abaixo passam | M |
| **A1** | Tirar do `src-tauri` o que os dois apps usam; TLS para Android | O desktop funciona igual, com os mesmos testes | M |
| **A2** | Só Reprodutor: parear, tocar, tela parada, controle físico (D1 a D5) | Um filme e um episódio vão do celular à TV e terminam | G |
| **A3** | Legendas dos Addons, torrents, sono e volta, taxa de quadros | Uma lista de verificação passa em Fire OS e em Android TV | G |
| **A4** | APK de 32 e 64 bits no `cd.sh` (D6) | Uma release traz os APKs e instala por cima da anterior | M |
| **A5** | Modo Completo no WebView | Todas as telas usáveis só com direcional, OK e Voltar | G |

**Aparelho do teste:** Fire TV Stick de 3ª geração (2020): 1 GB de RAM, 32 bits, Fire
OS 7. É o pior caso do alvo, então o que passar nele deve passar nos demais em
memória. Ele não cobre 4K, 64 bits, Google TV nem as regras do Android 10 em diante.

**Metas do A0** (propostas, não medidas):

- Só Reprodutor parado: até 150 MB de memória.
- 1080p por 2 horas com o Remote navegando ao mesmo tempo: sem fechar e com menos
  de 0,1% de quadros perdidos.
- Um vídeo HDR em 1080p: a TV entra em HDR, se ela o suportar. O 4K fica para a A3,
  num aparelho que o tenha.
- Um comando do Remote aparece na TV em até 300 ms.

Se a memória não passar, a saída é reduzir o que o Host mantém carregado. Se o
Media3 não passar, a D2 é revista.

**Ordem sugerida:** H0 → H1 e A0 em paralelo → H2 → A1 → A2 → A3 → A4 → H3 → H4 → A5.
H1 e H2 vêm antes da TV porque são o que evita digitar no controle. O Modo Completo
fica por último porque é o mais caro e atende os aparelhos que menos precisam.

## 6. Riscos

| Risco | Como tratar |
|---|---|
| Memória em sticks de 1 GB | A0 antes de tudo; sem WebView no Só Reprodutor |
| WebView antigo no Fire OS não roda a interface | Testar no início do A5; afeta só o Modo Completo |
| A API do Stremio não é documentada e pode mudar | Tudo atrás de um seam; falhar mantém o que já está no Host |
| Um erro no sync apagar Addons da conta | Nunca enviar após falha; guardar a última lista lida antes da primeira gravação |
| O CI não testa vídeo em TV | Lista de verificação manual por ADB, como já se faz no Windows |
| Android SDK e NDK aumentam a imagem de desenvolvimento | Imagem separada, usada só quando o PR toca no Android |

## 7. Fora deste plano

- Escolher entre vários Hosts numa página só do Remote. Cada TV tem seu endereço.
- Copiar preferências e a chave do TMDB entre Hosts. O arquivo de Export não passa
  pelo Remote (ADR-0055).
- Dois Addons com o mesmo id ativos ao mesmo tempo.
- Atualização automática dentro do app Android.
