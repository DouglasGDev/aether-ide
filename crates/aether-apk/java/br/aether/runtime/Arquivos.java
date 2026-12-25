package br.aether.runtime;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.FileNotFoundException;

/**
 * Empresta à câmera o arquivo em que ela grava a foto, e só esse. A foto fica dentro do app,
 * sem passar pela galeria nem pedir acesso ao armazenamento.
 */
public final class Arquivos extends ContentProvider {
    private static final String NOME = "camera.jpg";

    static File daCamera(Context contexto) {
        return new File(contexto.getCacheDir(), NOME);
    }

    static Uri enderecoDaCamera(Context contexto) {
        return Uri.parse("content://" + contexto.getPackageName() + ".arquivos/" + NOME);
    }

    @Override
    public ParcelFileDescriptor openFile(Uri endereco, String modo) throws FileNotFoundException {
        if (!("/" + NOME).equals(endereco.getPath())) {
            throw new FileNotFoundException(endereco.toString());
        }
        return ParcelFileDescriptor.open(
                daCamera(getContext()), ParcelFileDescriptor.parseMode(modo));
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri endereco) {
        return "image/jpeg";
    }

    @Override
    public Cursor query(Uri e, String[] p, String s, String[] a, String o) {
        return null;
    }

    @Override
    public Uri insert(Uri endereco, ContentValues valores) {
        return null;
    }

    @Override
    public int delete(Uri endereco, String selecao, String[] argumentos) {
        return 0;
    }

    @Override
    public int update(Uri endereco, ContentValues valores, String selecao, String[] argumentos) {
        return 0;
    }
}
