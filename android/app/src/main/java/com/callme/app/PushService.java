package com.callme.app;

import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

import androidx.core.app.NotificationCompat;

import com.google.firebase.messaging.FirebaseMessagingService;
import com.google.firebase.messaging.RemoteMessage;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Map;

/** Recebe o aviso de mensagem nova, mesmo com o app fechado. */
public class PushService extends FirebaseMessagingService {
    private static final String CHANNEL = "mensagens";

    /** O código Rust lê este arquivo e registra o aparelho na conta. */
    static void saveToken(Context context, String token) {
        try (FileOutputStream out = new FileOutputStream(new File(context.getFilesDir(), "fcm_token"))) {
            out.write(token.getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            Log.w("CallMe", "não foi possível guardar o token", e);
        }
    }

    @Override
    public void onNewToken(String token) {
        saveToken(this, token);
    }

    @Override
    public void onMessageReceived(RemoteMessage message) {
        Map<String, String> data = message.getData();
        String from = data.get("from");
        if (MainActivity.visible || from == null) {
            return;
        }
        NotificationManager manager = getSystemService(NotificationManager.class);
        manager.createNotificationChannel(
                new NotificationChannel(CHANNEL, "Mensagens", NotificationManager.IMPORTANCE_HIGH));
        Intent open = new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        NotificationCompat.Builder notification = new NotificationCompat.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_notify_chat)
                .setContentTitle(data.get("title"))
                .setContentText(String.valueOf(data.get("body")).replaceAll("(📷 Foto) #[0-9a-f]{32}", "$1"))
                .setAutoCancel(true)
                .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE));
        manager.notify(from.hashCode(), notification.build());
    }
}
