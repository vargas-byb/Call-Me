# Call-Me

Visual todo em **preto e branco**, no estilo do WhatsApp.

App de celular (Android) feito em **Rust** com [egui/eframe](https://github.com/emilk/egui).

## Telas

1. **Nome**: fundo preto, logo, "Qual o seu nome?", barra arredondada e botão "Continuar". O teclado abre sozinho.
2. **Olá, {nome}** com barra inferior de cinco abas:
   - **Conversas**: lista e chat no estilo WhatsApp.
   - **Mídias**: feed no estilo Twitter, com foto ou vídeo, título e legenda.
   - **Anotações**: bloco de notas visível para todos. Só o dono (ou editores que ele adicionar) altera.
   - **Ligações**: tela "Em breve".
   - **Você**: perfil (foto, nome, bio) e configurações.

> **Estado atual:** tudo fica salvo **apenas no aparelho** (arquivo JSON). Conversar com outras pessoas,
> ver mídias e anotações de outros usuários exige um servidor, que ainda não existe. As regras de
> permissão das anotações já estão no código e passam a valer de verdade quando houver contas e servidor.

## Baixar o APK

1. Abra a aba **Actions** deste repositório e entre na execução mais recente de **Gerar APK (Android)**.
2. Em **Artifacts**, baixe **Call-Me-apk** (um .zip com o `Call-Me.apk`).
3. No celular, abra o `.apk` e permita instalar de fontes desconhecidas quando o Android pedir.

Ao criar uma tag `v*` (ex.: `v0.1.0`), o APK também vai para **Releases**.

### Para atualizar sem desinstalar

O Android só instala uma versão por cima da outra se as duas tiverem a mesma assinatura. Cadastre em
**Settings → Secrets and variables → Actions → New repository secret**:

| Nome | Valor |
|---|---|
| `ANDROID_KEYSTORE_BASE64` | a chave (`.jks`) convertida em base64 |
| `ANDROID_KEYSTORE_PASSWORD` | a senha da chave |

O alias padrão é `callme` (mude com `ANDROID_KEY_ALIAS`; se a senha da chave for diferente, use `ANDROID_KEY_PASSWORD`).
Guarde a chave: sem ela não dá para atualizar quem já instalou. Nunca a envie para o repositório.

Sem os Secrets, cada build usa uma chave temporária e é preciso desinstalar antes de atualizar.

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
