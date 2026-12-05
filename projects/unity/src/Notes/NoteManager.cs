using System;
using System.Collections.Generic;
using EveryoneClient.Extensions;
using UnityEngine;
using EveryoneClient.UniverseLib.Utility;
using Debug = UnityEngine.Debug;

namespace EveryoneClient.Notes;

public class NoteManager : MonoBehaviour
{
#if CPP
    public NoteManager(IntPtr ptr) : base(ptr) { }
#endif

    public static NoteManager Instance { get; private set; }
    private readonly List<NoteObject> _notes = new();

    public static void Create()
    {
        if (!Instance.IsNullOrDestroyed())
        {
            Destroy(Instance.gameObject);
        }

        Instance = new GameObject().AddComponentSafe<NoteManager>();
        Instance.name = nameof(NoteManager);
    }

    private void OnDestroy()
    {
        Clear();
        Create();
    }

    public void AddNote(NoteObject note)
    {
        _notes.Add(note);
    }

    public void Clear()
    {
        foreach (var note in _notes)
        {
            if (note.IsNullOrDestroyed()) continue;
            Destroy(note.gameObject);
        }
        _notes.Clear();
    }
}