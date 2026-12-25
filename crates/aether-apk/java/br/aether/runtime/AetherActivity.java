package br.aether.runtime;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Matrix;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.media.ExifInterface;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.MediaStore;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayDeque;

/**
 * A atividade dos apps gerados: a NativeActivity com o que o Android só entrega a uma classe
 * Java, como a resposta da câmera e a do pedido de permissão.
 *
 * O Rust chama os métodos públicos e depois lê em {@link #proximaResposta()} uma linha por
 * pedido, com os campos separados por tabulação. Todo pedido que espera resposta recebe
 * exatamente uma: {@code foto}, {@code local}, {@code nada} (desistiu) ou {@code erro}.
 */
@SuppressWarnings("deprecation")
public final class AetherActivity extends NativeActivity {
    private static final int CAMERA = 1;
    private static final int GALERIA = 2;
    private static final int LOCAL = 3;
    /** O maior lado da foto que o app recebe: sobra para a tela e cabe na memória. */
    private static final int MAIOR_LADO = 1600;
    private static final long ESPERA_DO_LOCAL = 20_000;

    private final ArrayDeque<String> respostas = new ArrayDeque<>();
    private String destinoDaFoto = "";
    private String destinoDoLocal = "";

    public String proximaResposta() {
        synchronized (respostas) {
            return respostas.poll();
        }
    }

    private void responder(String... campos) {
        synchronized (respostas) {
            respostas.add(String.join("\t", campos));
        }
    }

    // A câmera é o app do aparelho: este não precisa da permissão de câmera.
    public void tirarFoto(String destino) {
        runOnUiThread(() -> {
            destinoDaFoto = destino;
            Arquivos.daCamera(this).delete();
            Uri uri = Arquivos.enderecoDaCamera(this);
            Intent pedido = new Intent(MediaStore.ACTION_IMAGE_CAPTURE)
                    .putExtra(MediaStore.EXTRA_OUTPUT, uri)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                            | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            pedido.setClipData(ClipData.newRawUri("foto", uri));
            abrirEsperando(pedido, CAMERA, "Este aparelho não tem app de câmera.");
        });
    }

    public void escolherFoto(String destino) {
        runOnUiThread(() -> {
            destinoDaFoto = destino;
            Intent pedido = new Intent(Intent.ACTION_GET_CONTENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("image/*");
            abrirEsperando(pedido, GALERIA, "Este aparelho não tem onde escolher fotos.");
        });
    }

    private void abrirEsperando(Intent pedido, int codigo, String semApp) {
        try {
            startActivityForResult(pedido, codigo);
        } catch (RuntimeException erro) {
            responder("erro", semApp);
        }
    }

    @Override
    protected void onActivityResult(int pedido, int resultado, Intent dados) {
        super.onActivityResult(pedido, resultado, dados);
        if (pedido != CAMERA && pedido != GALERIA) {
            return;
        }
        Uri origem = null;
        if (resultado == RESULT_OK) {
            if (pedido == CAMERA) {
                origem = Uri.fromFile(Arquivos.daCamera(this));
            } else if (dados != null) {
                origem = dados.getData();
            }
        }
        if (origem == null) {
            responder("nada");
            return;
        }
        final Uri escolhida = origem;
        final String destino = destinoDaFoto;
        new Thread(() -> guardarFoto(escolhida, destino)).start();
    }

    /** Reduz, endireita e guarda a foto numa pasta que só este app lê. */
    private void guardarFoto(Uri origem, String destino) {
        try {
            BitmapFactory.Options medida = new BitmapFactory.Options();
            medida.inJustDecodeBounds = true;
            try (InputStream entrada = getContentResolver().openInputStream(origem)) {
                BitmapFactory.decodeStream(entrada, null, medida);
            }
            BitmapFactory.Options corte = new BitmapFactory.Options();
            corte.inSampleSize = 1;
            while (Math.max(medida.outWidth, medida.outHeight) / corte.inSampleSize > MAIOR_LADO) {
                corte.inSampleSize *= 2;
            }
            Bitmap foto;
            try (InputStream entrada = getContentResolver().openInputStream(origem)) {
                foto = BitmapFactory.decodeStream(entrada, null, corte);
            }
            if (foto == null) {
                throw new IOException("imagem ilegível");
            }
            Matrix giro = new Matrix();
            try (InputStream entrada = getContentResolver().openInputStream(origem)) {
                giro.postRotate(graus(new ExifInterface(entrada)));
            }
            foto = Bitmap.createBitmap(foto, 0, 0, foto.getWidth(), foto.getHeight(), giro, true);
            File pasta = new File(getFilesDir(), "fotos");
            pasta.mkdirs();
            File arquivo = new File(pasta, "foto-" + System.currentTimeMillis() + ".jpg");
            try (OutputStream saida = new FileOutputStream(arquivo)) {
                foto.compress(Bitmap.CompressFormat.JPEG, 90, saida);
            }
            Arquivos.daCamera(this).delete();
            responder("foto", destino, arquivo.getAbsolutePath());
        } catch (Exception | OutOfMemoryError erro) {
            responder("erro", "Não consegui abrir a foto.");
        }
    }

    /** Quanto girar: a câmera costuma gravar deitado e anotar o lado certo no arquivo. */
    private static float graus(ExifInterface dados) {
        switch (dados.getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) {
            case ExifInterface.ORIENTATION_ROTATE_90:
                return 90;
            case ExifInterface.ORIENTATION_ROTATE_180:
                return 180;
            case ExifInterface.ORIENTATION_ROTATE_270:
                return 270;
            default:
                return 0;
        }
    }

    public void localizar(String destino) {
        runOnUiThread(() -> {
            destinoDoLocal = destino;
            if (checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION)
                    == PackageManager.PERMISSION_GRANTED) {
                buscarLocal();
            } else {
                requestPermissions(new String[] {
                        Manifest.permission.ACCESS_FINE_LOCATION,
                        Manifest.permission.ACCESS_COARSE_LOCATION}, LOCAL);
            }
        });
    }

    @Override
    public void onRequestPermissionsResult(int pedido, String[] permissoes, int[] resultados) {
        if (pedido != LOCAL) {
            return;
        }
        for (int resultado : resultados) {
            if (resultado == PackageManager.PERMISSION_GRANTED) {
                buscarLocal();
                return;
            }
        }
        // Lista vazia é o pedido atropelado por outro, não um "não" da pessoa.
        if (resultados.length == 0) {
            responder("nada");
        } else {
            responder("erro", "Sem permissão para saber a localização.");
        }
    }

    private void buscarLocal() {
        final LocationManager servico = (LocationManager) getSystemService(LOCATION_SERVICE);
        final String destino = destinoDoLocal;
        final class Busca implements LocationListener {
            private boolean acabou;

            @Override
            public void onLocationChanged(Location local) {
                entregar(local);
            }

            // Antes do Android 11 estes três não têm corpo pronto.
            @Override
            public void onStatusChanged(String fonte, int estado, Bundle extras) {
            }

            @Override
            public void onProviderEnabled(String fonte) {
            }

            @Override
            public void onProviderDisabled(String fonte) {
            }

            private void entregar(Location local) {
                if (acabou) {
                    return;
                }
                acabou = true;
                servico.removeUpdates(this);
                if (local == null) {
                    responder("erro", "Não consegui a localização. Ela está ligada no aparelho?");
                } else {
                    responder("local", destino, String.valueOf(local.getLatitude()),
                            String.valueOf(local.getLongitude()));
                }
            }
        }
        final Busca busca = new Busca();
        Location ultima = null;
        boolean pediu = false;
        for (String fonte : new String[] {
                LocationManager.NETWORK_PROVIDER, LocationManager.GPS_PROVIDER}) {
            try {
                if (!servico.isProviderEnabled(fonte)) {
                    continue;
                }
                if (ultima == null) {
                    ultima = servico.getLastKnownLocation(fonte);
                }
                servico.requestLocationUpdates(fonte, 0L, 0f, busca, Looper.getMainLooper());
                pediu = true;
            } catch (SecurityException | IllegalArgumentException erro) {
                // Só a aproximada liberada: o GPS recusa e a rede responde.
            }
        }
        final Location reserva = ultima;
        if (pediu) {
            new Handler(Looper.getMainLooper())
                    .postDelayed(() -> busca.entregar(reserva), ESPERA_DO_LOCAL);
        } else {
            busca.entregar(null);
        }
    }

    public void vibrar(int milissegundos) {
        try {
            Vibrator motor = (Vibrator) getSystemService(VIBRATOR_SERVICE);
            motor.vibrate(VibrationEffect.createOneShot(
                    Math.max(1, milissegundos), VibrationEffect.DEFAULT_AMPLITUDE));
        } catch (RuntimeException erro) {
            // Sem motor ou sem permissão: não vibrar não pode derrubar o app.
        }
    }

    public boolean compartilhar(String texto) {
        Intent envio = new Intent(Intent.ACTION_SEND)
                .setType("text/plain")
                .putExtra(Intent.EXTRA_TEXT, texto);
        return abrir(Intent.createChooser(envio, null));
    }

    public boolean abrirLink(String endereco) {
        return abrir(new Intent(Intent.ACTION_VIEW, Uri.parse(endereco)));
    }

    private boolean abrir(Intent pedido) {
        try {
            startActivity(pedido);
            return true;
        } catch (RuntimeException erro) {
            return false;
        }
    }
}
