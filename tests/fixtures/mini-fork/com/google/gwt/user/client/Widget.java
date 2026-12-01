package com.google.gwt.user.client;

import java.util.List;

public class Widget<T extends Comparable<T>> extends Window implements List<T>, Runnable {
    String nom;
    String[] tab;

    public Widget() {}

    public Widget(String nom, int n) {}

    public static String formater(String modele, Object... args) { return modele; }

    public <U> U ajouter(List<U> liste, T valeur) { return null; }

    public void inconnu(Mystere m) {}

    public void brut(int a[][]) {}

    public void run() {}

    public enum Etat { ACTIF, INACTIF }

    public @interface Marque { String valeur(); }

    public static class Interne {
        public Etat etat() { return null; }
    }
}
