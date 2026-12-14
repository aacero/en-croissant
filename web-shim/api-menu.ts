export class MenuItem {
  static async new(_opts?: unknown): Promise<MenuItem> {
    return new MenuItem();
  }
}

export class PredefinedMenuItem {
  static async new(_opts?: unknown): Promise<PredefinedMenuItem> {
    return new PredefinedMenuItem();
  }
}

export class Submenu {
  static async new(_opts?: unknown): Promise<Submenu> {
    return new Submenu();
  }
}

export class Menu {
  static async new(_opts?: unknown): Promise<Menu> {
    return new Menu();
  }

  async setAsAppMenu(): Promise<null> {
    return null;
  }
}
