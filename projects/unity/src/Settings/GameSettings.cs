using UnityEngine;

namespace EveryoneClient.Settings;

public class GameSettings
{
  /// <summary>
  /// Reserved component value in a search query. The engines resolve it to the
  /// object they already use as the main camera for rendering, including the
  /// MainCamera config, so the player anchor and the rendered camera match.
  /// </summary>
  public const string MainCameraQuery = "<MainCamera>";

  /// <summary>
  /// Reserved component value in a search query. Resolves to the object with the
  /// <c>Player</c> tag, which is the same object the player preset would find.
  /// </summary>
  public const string PlayerQuery = "<Player>";

  public class ObjectSearch
  {
    public SearchQuery[] Include;
    public SearchQuery[] Exclude;
  }

  public class SearchQuery
  {
    public string Component = "";
    public string Tag = "";
    public string ObjectName = "";
    public string ChildPath = "";
  }

  public class RenderingSettings
  {
    public string ShaderName = "";
    public int RenderQueue = 4000;
    public int Layer;
    public int SortOrder;
    public Color PrimaryColor = Color.white;
    public Color SecondaryColor = Color.black;
  }

  public float UnitsPerMeter = 1;
  public ObjectSearch LocalPlayer = new();
  public ObjectSearch MainCamera = new();
  public ObjectSearch Origin = new();
  public RenderingSettings Rendering = new();
}
