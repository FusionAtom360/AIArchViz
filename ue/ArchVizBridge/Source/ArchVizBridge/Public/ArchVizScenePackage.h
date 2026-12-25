// SPDX-License-Identifier: MIT
// Reading a Scene Package (spec 11.3): scene.json and the element GLBs.

#pragma once

#include "ArchVizDoor.h"
#include "CoreMinimal.h"

namespace ArchViz
{
	/** A labeled point of scene.json, in UE centimeters. */
	struct FFiducial
	{
		FString Name;
		FVector Position = FVector::ZeroVector;
	};

	/** A plan outline between two heights, in UE world centimeters. */
	struct FPrism
	{
		TArray<FVector2D> Outline;
		double ZMin = 0;
		double ZMax = 0;
	};

	/** The turn that lays a fixture and its light onto a sloped roof (DEC-296). */
	struct FTilt
	{
		FQuat Turn = FQuat::Identity;
		/** The point it turns about, in UE world centimeters. */
		FVector About = FVector::ZeroVector;
	};

	/** An element of scene.json. */
	struct FElement
	{
		FString Id;
		FString Kind;
		/** The human label (W-007, EQ-012); empty without one. */
		FString Label;
		/** An item's own name (T-618), which scene.json's `name` holds in
		 * place of the label; empty without one. */
		FString Name;
		/** The label, after the own name when there is one; empty without a label. */
		FString Title() const
		{
			return Name.IsEmpty() ? Label : FString::Printf(TEXT("%s (%s)"), *Name, *Label);
		}
		/** An occurrence's model is Generated (spec 12.4). */
		bool bGenerated = false;
		/** A catalog light fixture: scene.json's `casts_shadow` is false (T-560). */
		bool bFixture = false;
		/** Path of the element's GLB in the package; empty without a mesh. */
		FString Mesh;
		/** An occurrence's element type id; empty otherwise. */
		FString ElementType;
		/** Where the mesh's local origin sits, in UE centimeters. */
		FVector Translation = FVector::ZeroVector;
		/** Quarter turns counterclockwise, only for a model file; -1 for the other GLBs. */
		int32 Rotation = -1;
		/** Only for a door that opens; `Mesh` is then what stays in the wall. */
		TOptional<FDoor> Door;
		/** Only for a fixture on a sloped roof; the rest is as if level. */
		TOptional<FTilt> Tilt;
		/** Material id per slot name. */
		TMap<FString, FString> MaterialSlots;
		/** Solids to build collision from, in UE world centimeters. */
		TArray<FPrism> Collision;
	};

	enum class ELight : uint8
	{
		Point,
		Spot,
		Rect
	};

	/** A light of scene.json; spot and rect lights point down. */
	struct FLight
	{
		FString Id;
		ELight Kind = ELight::Point;
		double Lumens = 0;
		double Kelvin = 0;
		FVector Position = FVector::ZeroVector;
		/** The light names an IES profile. */
		bool bIes = false;
		/** The profile's package path, `assets/<sha256>.ies`; empty without one. */
		FString Ies;
		/** The loader gave the light its profile. */
		bool bIesApplied = false;
		/** Quarter turns counterclockwise of a fixture with a profile (DEC-456). */
		int32 Turns = 0;
		/** The whole beam angle of a spot light, when scene.json gives one. */
		TOptional<double> ConeDegrees;
		/** A rect light's extent along world X and Y, when scene.json gives it. */
		TOptional<FVector2D> SizeCm;
	};

	/** A value of scene.json still at its Proposed default, or missing. */
	struct FProposed
	{
		/** The entity's label, or the document field holding it. */
		FString Subject;
		/** JSON pointer to the value within the entity. */
		FString Field;
		/** The default as the user reads it; empty when there is none. */
		FString Display;
	};

	/** One line of the Proposed list (spec 12.4). */
	struct FProposedLine
	{
		/** Whose value it is: a label, a collection or a material's name. */
		FString Subject;
		/** "clearance", "light", "model": the kinds a group of lines names. */
		FString Kind;
		/** "clearance back". */
		FString What;
		/** "0'-6\"", "not set", "Generated". */
		FString Value;
	};

	/** The lines of one subject, in the list's order. */
	struct FProposedGroup
	{
		FString Subject;
		/** The kinds of its lines, each once: "clearance, light". */
		FString Kinds;
		TArray<FProposedLine> Lines;
	};

	/** A set of interchangeable options on an element or element type. */
	struct FVariantSlot
	{
		FString Id;
		FString Owner;
		/** "material", "model", "lighting" or "color_temperature". */
		FString Kind;
		TArray<FString> Options;
		/** One of Options. */
		FString Selected;
		/** The face of a wall a material slot is on, "left" or "right"; else empty (T-584). */
		FString Face;
		/** The model file each option draws, for a model slot; may lack an option. */
		TMap<FString, FString> Models;
		/** The elements a lighting slot is reached through (Q-147); empty for the others. */
		TArray<FString> Reach;
		/** The room's name of a lighting slot (T-602); empty in an older package. */
		FString OwnerName;
		/** What each option of a color temperature slot shows, in kelvin (DEC-85). */
		TMap<FString, int32> Kelvins;
		/** The fixtures E changes with a color temperature slot's owner, the owner among them. */
		TArray<FString> Group;
	};

	/** What one fixture's light shows while a lighting preset is selected. */
	struct FLightingEntry
	{
		/** The fixture, which is also the id of its light. */
		FString Fixture;
		double Lumens = 0;
		double Kelvin = 0;
		bool bOn = true;
	};

	/** An option of a lighting slot; a light it does not list keeps its own values. */
	struct FLightingPreset
	{
		FString Id;
		FString Name;
		TArray<FLightingEntry> Entries;
	};

	/** A named viewpoint (spec 12.6), in UE centimeters. */
	struct FBookmark
	{
		FString Id;
		FString Name;
		FVector Eye = FVector::ZeroVector;
		/** The elevation of its storey: the floor stood on. */
		double FloorZ = 0;
		/** UE yaw in degrees. */
		double Yaw = 0;
	};

	/** A material of scene.json (spec 10.1, 11.3). */
	struct FMaterial
	{
		FString Id;
		FString Name;
		/** "exact", "library", "generated" or "proxy". */
		FString Fidelity;
		/** The Proxy values: sRGB base color, roughness and metallic in 0 to 1. */
		FColor BaseColor = FColor(128, 128, 128);
		float Roughness = 0.5f;
		float Metallic = 0;
		/** One texture repeat in UE centimeters; only when bHasTile. */
		bool bHasTile = false;
		double TileWidthCm = 0;
		double TileHeightCm = 0;
		/** Package paths of the texture files, by map kind ("base_color", "normal", ...). */
		TMap<FString, FString> Textures;
		/** Glass (T-557): the opacity and roughness in 0 to 1 and the sRGB tint; only when bTransparent. */
		bool bTransparent = false;
		float Opacity = 1;
		FColor Tint = FColor::White;
		float GlassRoughness = 0;
	};

	/** The rule by which a site's clock changes itself. */
	enum class EDaylightSaving : uint8
	{
		None,
		UsCanada,
		Eu,
	};

	/** Where the building stands (T-603): what the sun by date and time needs. */
	struct FSite
	{
		/** Degrees, south and west negative. */
		double Latitude = 0;
		double Longitude = 0;
		/** Standard time's offset from UTC. */
		int32 OffsetMinutes = 0;
		EDaylightSaving Saving = EDaylightSaving::None;
		/** Degrees clockwise from true north to the top of the plan. */
		double NorthBearing = 0;
		/** The date the clock starts at. */
		int32 Month = 6;
		int32 Day = 21;
	};

	struct FScene
	{
		/** Unset while the document has no site. */
		TOptional<FSite> Site;
		FString ProjectId;
		FString ProjectName;
		/** The storeys' names, in the file's order. */
		TArray<FString> Storeys;
		TArray<FMaterial> Materials;
		TArray<FVariantSlot> VariantSlots;
		TArray<FLightingPreset> LightingPresets;
		/** By name, then id. */
		TArray<FBookmark> Bookmarks;
		/** A bookmark id; empty without one. */
		FString WalkStart;
		TArray<FFiducial> Fiducials;
		TArray<FElement> Elements;
		TArray<FLight> Lights;
		TArray<FProposed> Proposed;
	};

	/** The triangles of one primitive: `Num` of the indices from `First`. */
	struct FMeshPart
	{
		/** The face of a wall they are, "left" or "right"; else empty (T-584). */
		FString Face;
		int32 First = 0;
		int32 Num = 0;
	};

	/** Element-local triangles in UE centimeters. */
	struct FMesh
	{
		TArray<FVector> Positions;
		TArray<int32> Indices;
		/** In the file's order; together they are all of Indices. */
		TArray<FMeshPart> Parts;
	};

	/** A world point in nanometers as UE centimeters: (x, -y, z) (spec 5.4). */
	ARCHVIZBRIDGE_API FVector WorldNmToUe(double X, double Y, double Z);

	/** Parses scene.json. A mesh path that leaves the package is an error. */
	ARCHVIZBRIDGE_API bool ParseScene(const FString& Json, FScene& Out, FString& Error);

	/**
	 * The lines of the Proposed list (spec 12.4): each Proposed item, then
	 * each Generated model and material, then each IES profile not applied.
	 */
	ARCHVIZBRIDGE_API TArray<FProposedLine> ProposedLines(const FScene& Scene);

	/** The same as text: "<subject> <what>: <value>". */
	ARCHVIZBRIDGE_API TArray<FString> ProposedList(const FScene& Scene);
	ARCHVIZBRIDGE_API FString ProposedText(const FProposedLine& Line);

	/** The lines by subject, the subjects in the order they first come. */
	ARCHVIZBRIDGE_API TArray<FProposedGroup> ProposedGroups(const TArray<FProposedLine>& Lines);

	/**
	 * Reads the vertex and index buffers of an element GLB. glTF is
	 * (x, z, -y) in meters, so UE = (x, z, y) * 100. Winding is kept: the
	 * mirror to UE's left-handed frame already gives UE's front faces.
	 */
	ARCHVIZBRIDGE_API bool ReadGlb(TConstArrayView<uint8> Bytes, FMesh& Out, FString& Error);
}
