<div align="center">

<img src="docs/icon.png" alt="Ícone do Call-Me" width="140">

# Call-Me

**Conversas, mídias e anotações em um só app, num visual todo em preto e branco.**

[![Gerar APK](https://github.com/vargas-byb/Call-Me/actions/workflows/android.yml/badge.svg)](https://github.com/vargas-byb/Call-Me/actions/workflows/android.yml)
![Android 9+](https://img.shields.io/badge/Android-9%2B-000000?logo=android&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)
![egui](https://img.shields.io/badge/UI-egui-000000)

[Telas](#-telas) · [Recursos](#-recursos) · [Instalação](#-instalação) · [Desenvolvimento](#-desenvolvimento) · [Próximos passos](#-próximos-passos)

</div>

---

## 📱 Telas

| Conversas | Chat | Mídias | Anotações | Você |
|:---:|:---:|:---:|:---:|:---:|
| <img src="docs/screens/conversas.png" width="160" alt="Lista de conversas"> | <img src="docs/screens/chat.png" width="160" alt="Chat"> | <img src="docs/screens/midias.png" width="160" alt="Feed de mídias"> | <img src="docs/screens/anotacoes.png" width="160" alt="Anotações"> | <img src="docs/screens/perfil.png" width="160" alt="Perfil"> |

<sub>Capturas feitas na versão de desenvolvimento (computador), com dados de exemplo.</sub>

## ✨ Recursos

| | |
|---|---|
| 💬 **Conversas** | Chat com áudio (pausar, excluir, enviar), emojis por categoria, editar e apagar; mensagens somem após 7 dias |
| 👥 **Grupos** | Nome, foto e descrição, admins, permissões e até 256 pessoas, no app e na web |
| 🖼️ **Mídias** | Feed com foto, GIF ou vídeo, título, legenda e curtidas |
| 📝 **Anotações** | Bloco de notas em que só o dono e os editores adicionados alteram |
| 📞 **Ligações** | Em breve |
| 👤 **Perfil** | Foto, nome, bio e quatro tamanhos de texto |
| 🎞️ **Animações** | Transições, efeito de mola e entradas em cascata inspiradas no iOS |
| 📐 **Tela adaptável** | Respeita barra de status, recorte da câmera, botões do sistema e teclado |

> [!IMPORTANT]
> O app e o site usam a **mesma conta**: mensagens, mídias e anotações ficam no servidor (HTTPS, **sem criptografia de ponta a ponta**).

## 📥 Instalação

1. Abra a aba [**Actions**](https://github.com/vargas-byb/Call-Me/actions/workflows/android.yml) e entre na execução mais recente com ✅.
2. Em **Artifacts**, baixe **Call-Me-apk** (é preciso estar logado no GitHub).
3. Extraia o `.zip` e abra o `Call-Me.apk` no celular.
4. Se o Android pedir, permita instalar de fontes desconhecidas.

Requer **Android 9 ou superior** em aparelho de 64 bits (arm64). Cada atualização da `main` publica o APK em **Releases** (`v0.1.N`), e tags `v*` também.

### Atualizar sem desinstalar

O Android só instala uma versão por cima da outra se as duas tiverem a **mesma assinatura**. Para isso, cadastre em **Settings → Secrets and variables → Actions**:

| Secret | Valor | Obrigatório |
|---|---|:---:|
| `ANDROID_KEYSTORE_BASE64` | Arquivo da chave (`.jks`) em base64 | ✅ |
| `ANDROID_KEYSTORE_PASSWORD` | Senha da chave | ✅ |
| `ANDROID_KEY_ALIAS` | Alias da chave (padrão: `callme`) | |
| `ANDROID_KEY_PASSWORD` | Senha do alias, se for diferente | |

Sem esses Secrets, cada build usa uma chave temporária e é preciso desinstalar antes de atualizar.

## 🛠 Desenvolvimento

### Tecnologias

- **[Rust](https://www.rust-lang.org/)** para toda a interface e a lógica
- **[egui / eframe](https://github.com/emilk/egui)** para desenhar as telas
- **Java** (uma `GameActivity`) para a integração com o Android
- **GitHub Actions** para gerar o APK automaticamente

### Estrutura

```
src/
├── app.rs          navegação, transições e estado do app
├── anim.rs         animações
├── theme.rs        cores, ícones e componentes
├── data.rs         modelos e armazenamento (JSON)
├── platform.rs     ponte com o Android (teclado, fotos, vídeos)
└── screens/        uma tela por arquivo
android/            projeto Gradle que empacota o app
docs/               ícone e capturas deste README
```

### Rodar no computador

```bash
cargo run
```

Escolher e abrir fotos ou vídeos só funciona no Android.

### Site e servidor

- `web/`: site e Call-Me Web (Worker `call-me-site`, só arquivos estáticos).
- `web-server/`: API usada pela web e pelo app (Worker `call-me`, D1 e KV).

```bash
cd web-server
npx wrangler d1 execute call-me --remote --file migration.sql   # uma única vez
npx wrangler deploy
```

Teste: rode `npx wrangler dev --port 8788` (com `schema.sql` e `migration.sql` no banco local) e
`CALL_ME_TEST_SERVER=http://127.0.0.1:8788 cargo test -- --include-ignored`.

### Notificações (Firebase)

1. Crie um projeto no [Firebase](https://console.firebase.google.com) e adicione um app Android com o pacote `com.callme.app`.
2. Coloque o `google-services.json` em `android/app/`.
3. Em *Configurações do projeto → Contas de serviço*, gere uma chave e salve no servidor:
   `npx wrangler secret put FCM_SERVICE_ACCOUNT` (cole o JSON). **Não envie essa chave para o GitHub.**

### Compilar o APK localmente

Requer JDK 17, Gradle 8.14, Android SDK 36 e NDK 28.

```bash
cargo install cargo-ndk
rustup target add aarch64-linux-android

cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release --lib
gradle -p android assembleRelease
```

O APK é gerado em `android/app/build/outputs/apk/release/`.

## 🗺 Próximos passos

- [x] Mesma conta no app e na web
- [x] Notificações de mensagem
- [x] Publicações e anotações de todos
- [ ] Ligações

---

<div align="center">
<sub>Feito pela <a href="https://byb.dev.br">byb</a></sub>
</div>
