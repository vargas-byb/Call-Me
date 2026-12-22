# Call-Me

Visual todo em **preto e branco**, no estilo do WhatsApp.

App de celular (Android) feito em **Rust** com [egui/eframe](https://github.com/emilk/egui).

## Telas

1. **Entrada**: criar conta ou entrar com usuário e senha.
2. **Olá, {nome}** com barra inferior de cinco abas:
   - **Conversas**: lista e chat no estilo WhatsApp.
   - **Mídias**: feed no estilo Twitter, com foto ou vídeo, título e legenda.
   - **Anotações**: bloco de notas visível para todos. Só o dono (ou editores que ele adicionar) altera.
   - **Ligações**: tela "Em breve".
   - **Você**: perfil (foto, nome, bio) e configurações.

> **Contas e servidor:** cada pessoa cria usuário e senha. Conversas, mídias e anotações passam pelo
> servidor em `server/`. As mensagens **não** têm criptografia de ponta a ponta: quem administra o
> servidor consegue lê-las. Não há notificações com o app fechado.

## Publicar o servidor (Cloudflare)

```
cd server
npm install
npx wrangler login
npx wrangler d1 create call-me          # copie o database_id para wrangler.toml
npx wrangler kv namespace create call-me-media   # copie o id para wrangler.toml
npm run db:remote
npm run deploy
```

Depois, em *Settings > Secrets and variables > Actions > Variables* do GitHub, crie `CALLME_SERVER`
com o endereço `https://...` devolvido. Sem isso, o app pede o endereço na tela de entrada.

Para testar localmente: `npm run db:local && npm run dev`, depois `npm test`.

## Baixar o APK

1. Abra a aba **Actions** deste repositório e entre na execução mais recente de **Gerar APK (Android)**.
2. Em **Artifacts**, baixe **Call-Me-apk** (um .zip com o `Call-Me.apk`).
3. No celular, abra o `.apk` e permita instalar de fontes desconhecidas quando o Android pedir.

Ao criar uma tag `v*` (ex.: `v0.1.0`), o APK também vai para **Releases**.

**Assinatura:** sem configuração, cada build usa uma chave temporária (para atualizar por cima de uma
versão instalada, desinstale antes). Para ter assinatura estável, crie os Secrets
`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` e `ANDROID_KEY_PASSWORD`.

**Código de convite:** para só entrar quem você convidar, rode `npx wrangler secret put INVITE_CODE`
dentro de `server/`. Sem esse segredo, o cadastro fica aberto.

## Estrutura

```
src/            código Rust (telas em src/screens, dados em data.rs, tema em theme.rs)
android/        projeto Gradle mínimo que empacota a .so do Rust num APK
.github/        workflow que compila tudo e publica o APK
```

## Rodar no computador (para desenvolver)

```
cargo run
```

O seletor de foto/vídeo só existe no Android.

## Compilar o APK localmente

Precisa de Android SDK + NDK 28, `cargo install cargo-ndk`, `rustup target add aarch64-linux-android`:

```
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release --lib
gradle -p android assembleRelease
```

Para incluir celulares 32 bits, adicione `-t armeabi-v7a` (e o alvo `armv7-linux-androideabi`).
