/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  darkMode: "class",
  theme: {
    extend: {
      colors: {
        surface: {
          950: "#090d16",
          900: "#0f1623",
          850: "#151e2e",
          800: "#1b2538",
          700: "#27344d",
        },
      },
    },
  },
  plugins: [],
};
