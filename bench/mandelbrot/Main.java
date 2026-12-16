// Counts the points of a 1000 x 1000 grid that stay in the Mandelbrot set for 50 iterations.
public class Main {
    static final int SIZE = 1000;
    static final int ITERATIONS = 50;

    static boolean inside(double cr, double ci) {
        double zr = 0.0, zi = 0.0;
        for (int k = 0; k < ITERATIONS; k++) {
            double r2 = zr * zr, i2 = zi * zi;
            if (r2 + i2 > 4.0) return false;
            zi = 2.0 * zr * zi + ci;
            zr = r2 - i2 + cr;
        }
        return true;
    }

    public static void main(String[] args) {
        int count = 0;
        for (int y = 0; y < SIZE; y++) {
            double ci = y * 3.0 / SIZE - 1.5;
            for (int x = 0; x < SIZE; x++) {
                double cr = x * 3.0 / SIZE - 2.0;
                if (inside(cr, ci)) count++;
            }
        }
        System.out.println(count);
    }
}
