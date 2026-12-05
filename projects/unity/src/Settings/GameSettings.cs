namespace EveryoneClient.Settings;

public class GameSettings
{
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
  }

  public float UnitsPerMeter = 1;
  public ObjectSearch LocalPlayer = new();
  public ObjectSearch MainCamera = new();
  public ObjectSearch Origin = new();
  public RenderingSettings Rendering = new();
}
