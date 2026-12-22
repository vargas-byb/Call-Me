package com.callme.app;

import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.ImageDecoder;
import android.net.Uri;
import android.os.Bundle;
import android.util.Log;
import android.view.MotionEvent;
import android.view.View;
import android.widget.Toast;

import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContracts;
import androidx.core.content.FileProvider;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;

import com.google.androidgamesdk.GameActivity;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Activity do Call-Me. Toda a interface é desenhada pelo código Rust; esta classe
 * só cuida do que o Android exige em Java: escolher foto/vídeo e abrir mídia.
 */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("call_me");
    }

    private static final String TAG = "CallMe";

    private boolean pendingSquare = false;
    private View content;

    /**
     * Encolhe a área de desenho para ela nunca ficar atrás da barra de status,
     * do recorte da câmera, dos botões de navegação ou do teclado.
     */
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        content = findViewById(android.R.id.content);
        ViewCompat.setOnApplyWindowInsetsListener(content, (view, insets) -> {
            Insets bars = insets.getInsets(
                    WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
            Insets ime = insets.getInsets(WindowInsetsCompat.Type.ime());
            view.setPadding(bars.left, bars.top, bars.right, Math.max(bars.bottom, ime.bottom));
            return WindowInsetsCompat.CONSUMED;
        });
    }

    /** Os toques chegam em coordenadas da janela; converte para a área de desenho. */
    @Override
    public boolean onTouchEvent(MotionEvent event) {
        if (content == null) {
            return super.onTouchEvent(event);
        }
        MotionEvent moved = MotionEvent.obtain(event);
        moved.offsetLocation(-content.getPaddingLeft(), -content.getPaddingTop());
        try {
            return super.onTouchEvent(moved);
        } finally {
            moved.recycle();
        }
    }

    private final ActivityResultLauncher<String[]> picker =
            registerForActivityResult(new ActivityResultContracts.OpenDocument(), uri -> {
                if (uri != null) {
                    importMedia(uri, pendingSquare);
                }
            });

    /** Chamado pelo Rust. mode: 0 = foto, 1 = vídeo. */
    public void pickMedia(final int mode, final boolean square) {
        runOnUiThread(() -> {
            pendingSquare = square;
            String[] types = mode == 1 ? new String[]{"video/*"} : new String[]{"image/*"};
            try {
                picker.launch(types);
            } catch (Throwable t) {
                Log.e(TAG, "não foi possível abrir o seletor", t);
            }
        });
    }

    /** Chamado pelo Rust: abre a foto/vídeo no visualizador do sistema. */
    public void openMedia(final String path, final String mime) {
        runOnUiThread(() -> {
            try {
                File file = new File(path);
                Uri uri = FileProvider.getUriForFile(this, getPackageName() + ".fileprovider", file);
                Intent intent = new Intent(Intent.ACTION_VIEW);
                intent.setDataAndType(uri, mime);
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivity(intent);
            } catch (Throwable t) {
                Log.e(TAG, "não foi possível abrir a mídia", t);
                Toast.makeText(this, "Não foi possível abrir este arquivo.", Toast.LENGTH_SHORT).show();
            }
        });
    }

    /** Chamado pelo Rust: abre o menu "compartilhar" (que também permite copiar). */
    public void shareText(final String text) {
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_SEND);
            intent.setType("text/plain");
            intent.putExtra(Intent.EXTRA_TEXT, text);
            startActivity(Intent.createChooser(intent, "Meu código Call-Me"));
        });
    }

    private void importMedia(final Uri uri, final boolean square) {
        new Thread(() -> {
            boolean video = false;
            File out = null;
            try {
                String mime = getContentResolver().getType(uri);
                video = mime != null && mime.startsWith("video/");
                File dir = new File(getFilesDir(), "media");
                if (!dir.exists() && !dir.mkdirs()) {
                    throw new IOException("não foi possível criar a pasta de mídia");
                }
                String base = "m" + System.currentTimeMillis();
                if (video) {
                    out = new File(dir, base + ".mp4");
                    copy(uri, out);
                } else {
                    out = new File(dir, base + ".jpg");
                    saveImage(uri, out, square);
                }
                nativeOnMediaPicked(out.getAbsolutePath(), video);
            } catch (Throwable t) {
                Log.e(TAG, "falha ao importar a mídia", t);
                if (out != null && out.exists() && !out.delete()) {
                    Log.w(TAG, "não foi possível apagar o arquivo incompleto");
                }
                // Caminho vazio avisa o app de que a importação falhou.
                nativeOnMediaPicked("", video);
            }
        }, "call-me-import").start();
    }

    private void copy(Uri uri, File out) throws IOException {
        try (InputStream in = getContentResolver().openInputStream(uri);
             OutputStream os = new FileOutputStream(out)) {
            if (in == null) {
                throw new IOException("arquivo indisponível");
            }
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                os.write(buf, 0, n);
            }
        }
    }

    /** Reduz a foto (e corrige a rotação) para não pesar na memória; recorta quadrado se pedido. */
    private void saveImage(Uri uri, File out, boolean square) throws IOException {
        final int limit = square ? 768 : 1280;
        ImageDecoder.Source source = ImageDecoder.createSource(getContentResolver(), uri);
        Bitmap bmp = ImageDecoder.decodeBitmap(source, (decoder, info, src) -> {
            decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
            int w = info.getSize().getWidth();
            int h = info.getSize().getHeight();
            int max = Math.max(w, h);
            if (max > limit) {
                float f = (float) limit / max;
                decoder.setTargetSize(Math.max(1, Math.round(w * f)), Math.max(1, Math.round(h * f)));
            }
        });
        if (square) {
            int side = Math.min(bmp.getWidth(), bmp.getHeight());
            int x = (bmp.getWidth() - side) / 2;
            int y = (bmp.getHeight() - side) / 2;
            bmp = Bitmap.createBitmap(bmp, x, y, side, side);
        }
        try (FileOutputStream fos = new FileOutputStream(out)) {
            bmp.compress(Bitmap.CompressFormat.JPEG, 88, fos);
        }
    }

    private native void nativeOnMediaPicked(String path, boolean isVideo);
}
