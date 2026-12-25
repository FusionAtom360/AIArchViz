// SPDX-License-Identifier: MIT

#include "ArchVizScenePackage.h"

#include "ArchVizLoadCommon.h"

#include "ArchVizPackageJson.h"
#include "Misc/DateTime.h"
#include "Misc/Paths.h"

namespace ArchViz
{
	namespace
	{
		using namespace PackageJson;

		constexpr double NmPerCm = 1e7;

		/** Whether a path names a file inside the package folder. */
		bool Inside(const FString& Path)
		{
			return !Path.IsEmpty() && FPaths::IsRelative(Path) && !Path.StartsWith(TEXT("/")) &&
				!Path.StartsWith(TEXT("\\")) && !Path.Contains(TEXT(":")) && !Path.Contains(TEXT(".."));
		}

		bool Pair(const TSharedPtr<FJsonValue>& Value, double& X, double& Y)
		{
			const TArray<TSharedPtr<FJsonValue>>* At = nullptr;
			return Value->TryGetArray(At) && At->Num() == 2 && (*At)[0]->TryGetNumber(X) && (*At)[1]->TryGetNumber(Y);
		}

		/** `kelvins`, one for every option, and `group` of a color temperature slot (DEC-85). */
		bool ParseColorTemperature(const FJsonObject& Object, FVariantSlot& Out)
		{
			const TSharedPtr<FJsonObject>* Kelvins = nullptr;
			const TArray<TSharedPtr<FJsonValue>>* Group = nullptr;
			if (!Object.TryGetObjectField(TEXT("kelvins"), Kelvins) || !Object.TryGetArrayField(TEXT("group"), Group))
			{
				return false;
			}
			for (const FString& Option : Out.Options)
			{
				double Kelvin = 0;
				if (!(*Kelvins)->TryGetNumberField(Option, Kelvin) || !(Kelvin > 0))
				{
					return false;
				}
				Out.Kelvins.Add(Option, static_cast<int32>(Kelvin));
			}
			for (const TSharedPtr<FJsonValue>& Value : *Group)
			{
				FString Fixture;
				if (!Value->TryGetString(Fixture))
				{
					return false;
				}
				Out.Group.Add(MoveTemp(Fixture));
			}
			return true;
		}

		/** `material_slots` and `collision` of an element; both may be absent. */
		bool ParseSolids(const FJsonObject& Object, FElement& Out)
		{
			const TSharedPtr<FJsonObject>* Slots = nullptr;
			if (Object.TryGetObjectField(TEXT("material_slots"), Slots))
			{
				for (const auto& Slot : (*Slots)->Values)
				{
					FString Material;
					if (!Slot.Value->TryGetString(Material))
					{
						return false;
					}
					Out.MaterialSlots.Add(FString(Slot.Key), Material);
				}
			}
			FObjects Prisms;
			if (Object.HasField(TEXT("collision")) && !Objects(Object, TEXT("collision"), Prisms))
			{
				return false;
			}
			for (const TSharedPtr<FJsonObject>& P : Prisms)
			{
				FPrism Prism;
				const TArray<TSharedPtr<FJsonValue>>* Outline = nullptr;
				double ZMin = 0, ZMax = 0;
				if (!P->TryGetArrayField(TEXT("outline"), Outline) || Outline->Num() < 3 ||
					!P->TryGetNumberField(TEXT("z_min"), ZMin) || !P->TryGetNumberField(TEXT("z_max"), ZMax))
				{
					return false;
				}
				for (const TSharedPtr<FJsonValue>& Corner : *Outline)
				{
					double X = 0, Y = 0;
					if (!Pair(Corner, X, Y))
					{
						return false;
					}
					const FVector At = WorldNmToUe(X, Y, 0);
					Prism.Outline.Add(FVector2D(At.X, At.Y));
				}
				Prism.ZMin = WorldNmToUe(0, 0, ZMin).Z;
				Prism.ZMax = WorldNmToUe(0, 0, ZMax).Z;
				Out.Collision.Add(MoveTemp(Prism));
			}
			return true;
		}

		/** One row of `materials`. */
		bool ParseMaterial(const FJsonObject& Object, FMaterial& Out, FString& Error)
		{
			const TArray<TSharedPtr<FJsonValue>>* Color = nullptr;
			double Roughness = 0, Metallic = 0;
			if (!Object.TryGetStringField(TEXT("id"), Out.Id) || !Object.TryGetStringField(TEXT("name"), Out.Name) ||
				!Object.TryGetStringField(TEXT("fidelity"), Out.Fidelity) ||
				!Object.TryGetArrayField(TEXT("base_color"), Color) || Color->Num() != 3 ||
				!Object.TryGetNumberField(TEXT("roughness"), Roughness) ||
				!Object.TryGetNumberField(TEXT("metallic"), Metallic))
			{
				return Fail(Error, TEXT("scene.json: a material is incomplete"));
			}
			double Channels[3] = {};
			for (int32 I = 0; I < 3; ++I)
			{
				if (!(*Color)[I]->TryGetNumber(Channels[I]) || Channels[I] < 0 || Channels[I] > 255)
				{
					return Fail(Error, TEXT("scene.json: a material's base color is not three bytes"));
				}
			}
			Out.BaseColor = FColor(static_cast<uint8>(Channels[0]), static_cast<uint8>(Channels[1]),
				static_cast<uint8>(Channels[2]));
			Out.Roughness = static_cast<float>(Roughness / 1000);
			Out.Metallic = static_cast<float>(Metallic / 1000);

			// null without a tile size.
			const TSharedPtr<FJsonObject>* Tile = nullptr;
			if (Object.TryGetObjectField(TEXT("tile_size"), Tile))
			{
				double Width = 0, Height = 0;
				if (!(*Tile)->TryGetNumberField(TEXT("width"), Width) ||
					!(*Tile)->TryGetNumberField(TEXT("height"), Height) || !(Width > 0) || !(Height > 0))
				{
					return Fail(Error, TEXT("scene.json: a material's tile size is not two lengths"));
				}
				Out.bHasTile = true;
				Out.TileWidthCm = Width / NmPerCm;
				Out.TileHeightCm = Height / NmPerCm;
			}
			const TSharedPtr<FJsonObject>* Maps = nullptr;
			if (Object.TryGetObjectField(TEXT("textures"), Maps))
			{
				for (const auto& Map : (*Maps)->Values)
				{
					FString Path;
					if (!Map.Value->TryGetString(Path) || !Inside(Path))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: texture path of material '%s' leaves the package"), *Out.Name));
					}
					Out.Textures.Add(FString(Map.Key), Path);
				}
			}
			return ParseTransparency(Object, Out, Error);
		}

		/** The site (T-603); absent while the document has none. */
		bool ParseSite(const FJsonObject& Root, FScene& Out, FString& Error)
		{
			if (!Root.HasField(TEXT("site")))
			{
				return true;
			}
			const TSharedPtr<FJsonObject>* Object = nullptr;
			const TSharedPtr<FJsonObject>* Date = nullptr;
			double Latitude = 0, Longitude = 0, Offset = 0, North = 0, Month = 0, Day = 0;
			FString Saving;
			if (!Root.TryGetObjectField(TEXT("site"), Object) ||
				!(*Object)->TryGetNumberField(TEXT("latitude"), Latitude) ||
				!(*Object)->TryGetNumberField(TEXT("longitude"), Longitude) ||
				!(*Object)->TryGetNumberField(TEXT("utc_offset"), Offset) ||
				!(*Object)->TryGetStringField(TEXT("daylight_saving"), Saving) ||
				!(*Object)->TryGetNumberField(TEXT("north_bearing"), North) ||
				!(*Object)->TryGetObjectField(TEXT("default_date"), Date) ||
				!(*Date)->TryGetNumberField(TEXT("month"), Month) || !(*Date)->TryGetNumberField(TEXT("day"), Day))
			{
				return Fail(Error, TEXT("scene.json: the site is incomplete"));
			}
			const bool bUs = Saving == TEXT("us_canada"), bEu = Saving == TEXT("eu");
			if (!(FMath::Abs(Latitude) <= 90e6 && FMath::Abs(Longitude) <= 180e6 && Offset >= -720 && Offset <= 840 &&
					North >= 0 && North < 360e6 && Month >= 1 && Month <= 12 && Day >= 1 &&
					Day <= FDateTime::DaysInMonth(2026, static_cast<int32>(Month))) ||
				(!bUs && !bEu && Saving != TEXT("none")))
			{
				return Fail(Error, TEXT("scene.json: a value of the site is out of range"));
			}
			FSite Site;
			Site.Latitude = Latitude / 1e6;
			Site.Longitude = Longitude / 1e6;
			Site.OffsetMinutes = static_cast<int32>(Offset);
			Site.Saving = bUs ? EDaylightSaving::UsCanada : bEu ? EDaylightSaving::Eu : EDaylightSaving::None;
			Site.NorthBearing = North / 1e6;
			Site.Month = static_cast<int32>(Month);
			Site.Day = static_cast<int32>(Day);
			Out.Site = Site;
			return true;
		}

		/** The variant slots, bookmarks and walk start; all may be absent. */
		bool ParseInteraction(const FJsonObject& Root, FScene& Out, FString& Error)
		{
			const TSharedPtr<FJsonObject>* Project = nullptr;
			if (Root.TryGetObjectField(TEXT("project"), Project))
			{
				(*Project)->TryGetStringField(TEXT("id"), Out.ProjectId);
				(*Project)->TryGetStringField(TEXT("name"), Out.ProjectName);
			}

			FObjects Slots, Storeys, Bookmarks;
			if ((Root.HasField(TEXT("variant_slots")) && !Objects(Root, TEXT("variant_slots"), Slots)) ||
				(Root.HasField(TEXT("storeys")) && !Objects(Root, TEXT("storeys"), Storeys)) ||
				(Root.HasField(TEXT("camera_bookmarks")) && !Objects(Root, TEXT("camera_bookmarks"), Bookmarks)))
			{
				return Fail(Error, TEXT("scene.json: variant_slots, storeys or camera_bookmarks is not a list"));
			}
			for (const TSharedPtr<FJsonObject>& S : Slots)
			{
				FVariantSlot Slot;
				const TArray<TSharedPtr<FJsonValue>>* Options = nullptr;
				if (!S->TryGetStringField(TEXT("id"), Slot.Id) || !S->TryGetStringField(TEXT("owner"), Slot.Owner) ||
					!S->TryGetStringField(TEXT("kind"), Slot.Kind) ||
					!S->TryGetStringField(TEXT("selected"), Slot.Selected) ||
					!S->TryGetArrayField(TEXT("options"), Options))
				{
					return Fail(Error, TEXT("scene.json: a variant slot is incomplete"));
				}
				for (const TSharedPtr<FJsonValue>& Value : *Options)
				{
					FString Option;
					if (!Value->TryGetString(Option))
					{
						return Fail(Error, TEXT("scene.json: a variant option is not an id"));
					}
					Slot.Options.Add(MoveTemp(Option));
				}
				const TArray<TSharedPtr<FJsonValue>>* Reach = nullptr;
				if (S->TryGetArrayField(TEXT("reach"), Reach))
				{
					for (const TSharedPtr<FJsonValue>& Value : *Reach)
					{
						FString Element;
						if (!Value->TryGetString(Element))
						{
							return Fail(Error, TEXT("scene.json: a variant slot's reach is not an id"));
						}
						Slot.Reach.Add(MoveTemp(Element));
					}
				}
				S->TryGetStringField(TEXT("owner_name"), Slot.OwnerName);
				const bool bColor = Slot.Kind == TEXT("color_temperature");
				if ((!bColor && Slot.Kind != TEXT("material") && Slot.Kind != TEXT("model") &&
						Slot.Kind != TEXT("lighting")) ||
					!Slot.Options.Contains(Slot.Selected))
				{
					return Fail(Error, TEXT("scene.json: a variant slot's kind or selection is wrong"));
				}
				if (bColor && !ParseColorTemperature(*S, Slot))
				{
					return Fail(Error, TEXT("scene.json: a color temperature slot's kelvins or group are wrong"));
				}
				if (S->TryGetStringField(TEXT("face"), Slot.Face) &&
					(Slot.Kind != TEXT("material") || (Slot.Face != TEXT("left") && Slot.Face != TEXT("right"))))
				{
					return Fail(Error, TEXT("scene.json: a variant slot's face is wrong"));
				}
				Out.VariantSlots.Add(MoveTemp(Slot));
			}
			Out.VariantSlots.Sort([](const FVariantSlot& A, const FVariantSlot& B) { return A.Id < B.Id; });

			FObjects Presets;
			if (Root.HasField(TEXT("lighting_presets")) && !Objects(Root, TEXT("lighting_presets"), Presets))
			{
				return Fail(Error, TEXT("scene.json: lighting_presets is not a list"));
			}
			for (const TSharedPtr<FJsonObject>& P : Presets)
			{
				FLightingPreset Preset;
				FObjects Entries;
				if (!P->TryGetStringField(TEXT("id"), Preset.Id) || !P->TryGetStringField(TEXT("name"), Preset.Name) ||
					!Objects(*P, TEXT("entries"), Entries))
				{
					return Fail(Error, TEXT("scene.json: a lighting preset is incomplete"));
				}
				for (const TSharedPtr<FJsonObject>& E : Entries)
				{
					FLightingEntry Entry;
					if (!E->TryGetStringField(TEXT("fixture"), Entry.Fixture) ||
						!E->TryGetNumberField(TEXT("lumens"), Entry.Lumens) ||
						!E->TryGetNumberField(TEXT("kelvin"), Entry.Kelvin) ||
						!E->TryGetBoolField(TEXT("on"), Entry.bOn))
					{
						return Fail(Error, TEXT("scene.json: a lighting preset's entry is incomplete"));
					}
					Preset.Entries.Add(MoveTemp(Entry));
				}
				Out.LightingPresets.Add(MoveTemp(Preset));
			}

			TMap<FString, double> Elevations;
			for (const TSharedPtr<FJsonObject>& S : Storeys)
			{
				FString Id;
				double Elevation = 0;
				if (!S->TryGetStringField(TEXT("id"), Id) || !S->TryGetNumberField(TEXT("elevation"), Elevation))
				{
					return Fail(Error, TEXT("scene.json: a storey is incomplete"));
				}
				Elevations.Add(Id, Elevation);
				FString Name;
				if (S->TryGetStringField(TEXT("name"), Name))
				{
					Out.Storeys.Add(Name);
				}
			}
			for (const TSharedPtr<FJsonObject>& B : Bookmarks)
			{
				FBookmark Bookmark;
				FString Storey;
				double X = 0, Y = 0, Z = 0, Heading = 0;
				if (!B->TryGetStringField(TEXT("id"), Bookmark.Id) ||
					!B->TryGetStringField(TEXT("name"), Bookmark.Name) ||
					!B->TryGetStringField(TEXT("storey"), Storey) || !B->TryGetNumberField(TEXT("x"), X) ||
					!B->TryGetNumberField(TEXT("y"), Y) || !B->TryGetNumberField(TEXT("z"), Z) ||
					!B->TryGetNumberField(TEXT("heading_millidegrees"), Heading) || !Elevations.Contains(Storey))
				{
					return Fail(Error, TEXT("scene.json: a camera bookmark is incomplete"));
				}
				Bookmark.Eye = WorldNmToUe(X, Y, Z);
				Bookmark.FloorZ = WorldNmToUe(0, 0, Elevations[Storey]).Z;
				// Counterclockwise from east in plan; UE's yaw turns the other way.
				Bookmark.Yaw = -Heading / 1000;
				Out.Bookmarks.Add(MoveTemp(Bookmark));
			}
			Out.Bookmarks.Sort([](const FBookmark& A, const FBookmark& B) {
				const int32 Names = A.Name.Compare(B.Name, ESearchCase::CaseSensitive);
				return Names != 0 ? Names < 0 : A.Id < B.Id;
			});
			// null without one.
			Root.TryGetStringField(TEXT("default_walk_start"), Out.WalkStart);
			return true;
		}
	}

	FVector WorldNmToUe(double X, double Y, double Z)
	{
		return FVector(X / NmPerCm, -Y / NmPerCm, Z / NmPerCm);
	}

	bool ParseScene(const FString& Json, FScene& Out, FString& Error)
	{
		Out = FScene();
		TSharedPtr<FJsonObject> Root;
		if (!ParseObject(Json, Root))
		{
			return Fail(Error, TEXT("scene.json is not a JSON object"));
		}
		double Version = 0;
		FString Unit;
		const TSharedPtr<FJsonObject>* Frame = nullptr;
		FString Handedness;
		if (!Root->TryGetNumberField(TEXT("schema_version"), Version) || Version != 1)
		{
			return Fail(Error, TEXT("scene.json: schema_version is not 1"));
		}
		if (!Root->TryGetStringField(TEXT("unit"), Unit) || Unit != TEXT("nanometer") ||
			!Root->TryGetObjectField(TEXT("coordinate_system"), Frame) ||
			!(*Frame)->TryGetStringField(TEXT("handedness"), Handedness) || Handedness != TEXT("right"))
		{
			return Fail(Error, TEXT("scene.json: not right-handed nanometers"));
		}

		FObjects Fiducials, Elements;
		if (!Objects(*Root, TEXT("fiducials"), Fiducials) || !Objects(*Root, TEXT("elements"), Elements))
		{
			return Fail(Error, TEXT("scene.json: fiducials or elements is missing"));
		}
		for (const TSharedPtr<FJsonObject>& F : Fiducials)
		{
			FFiducial Fiducial;
			double X = 0, Y = 0, Z = 0;
			if (!F->TryGetStringField(TEXT("name"), Fiducial.Name) || !F->TryGetNumberField(TEXT("x"), X) ||
				!F->TryGetNumberField(TEXT("y"), Y) || !F->TryGetNumberField(TEXT("z"), Z))
			{
				return Fail(Error, TEXT("scene.json: a fiducial is incomplete"));
			}
			Fiducial.Position = WorldNmToUe(X, Y, Z);
			Out.Fiducials.Add(MoveTemp(Fiducial));
		}
		for (const TSharedPtr<FJsonObject>& E : Elements)
		{
			FElement Element;
			const TArray<TSharedPtr<FJsonValue>>* At = nullptr;
			double X = 0, Y = 0, Z = 0;
			if (!E->TryGetStringField(TEXT("id"), Element.Id) || !E->TryGetStringField(TEXT("kind"), Element.Kind) ||
				!E->TryGetArrayField(TEXT("translation"), At) || At->Num() != 3 || !(*At)[0]->TryGetNumber(X) ||
				!(*At)[1]->TryGetNumber(Y) || !(*At)[2]->TryGetNumber(Z))
			{
				return Fail(Error, TEXT("scene.json: an element is incomplete"));
			}
			// "mesh" is null for an element with nothing to draw.
			if (E->TryGetStringField(TEXT("mesh"), Element.Mesh) && !Inside(Element.Mesh))
			{
				return Fail(Error, FString::Printf(TEXT("scene.json: mesh path '%s' leaves the package"), *Element.Mesh));
			}
			Element.Translation = WorldNmToUe(X, Y, Z);
			// Both null for most elements.
			E->TryGetStringField(TEXT("label"), Element.Label);
			bool bCastsShadow = true;
			Element.bFixture = E->TryGetBoolField(TEXT("casts_shadow"), bCastsShadow) && !bCastsShadow;
			const TSharedPtr<FJsonObject>* Occurrence = nullptr;
			FString Fidelity;
			if (E->TryGetObjectField(TEXT("occurrence"), Occurrence))
			{
				Element.bGenerated =
					(*Occurrence)->TryGetStringField(TEXT("fidelity"), Fidelity) && Fidelity == TEXT("generated");
				(*Occurrence)->TryGetStringField(TEXT("element_type"), Element.ElementType);
				if (E->TryGetStringField(TEXT("name"), Element.Name) && Element.Name == Element.Label)
				{
					Element.Name.Reset();
				}
			}
			if (!ParseSolids(*E, Element))
			{
				return Fail(Error, TEXT("scene.json: an element's material slots or collision are malformed"));
			}
			Out.Elements.Add(MoveTemp(Element));
		}
		FObjects Lights;
		if (Root->HasField(TEXT("lights")) && !Objects(*Root, TEXT("lights"), Lights))
		{
			return Fail(Error, TEXT("scene.json: lights is not a list"));
		}
		for (const TSharedPtr<FJsonObject>& L : Lights)
		{
			FLight Light;
			if (!ParseLight(*L, Light))
			{
				return Fail(Error, TEXT("scene.json: a light is incomplete"));
			}
			Out.Lights.Add(MoveTemp(Light));
		}
		if (!ParseSite(*Root, Out, Error))
		{
			return false;
		}
		FObjects Materials;
		if (Root->HasField(TEXT("materials")) && !Objects(*Root, TEXT("materials"), Materials))
		{
			return Fail(Error, TEXT("scene.json: materials is not a list"));
		}
		for (const TSharedPtr<FJsonObject>& M : Materials)
		{
			FMaterial Material;
			if (!ParseMaterial(*M, Material, Error))
			{
				return false;
			}
			Out.Materials.Add(MoveTemp(Material));
		}
		FObjects Proposed;
		if (Root->HasField(TEXT("proposed_items")) && !Objects(*Root, TEXT("proposed_items"), Proposed))
		{
			return Fail(Error, TEXT("scene.json: proposed_items is not a list"));
		}
		for (const TSharedPtr<FJsonObject>& P : Proposed)
		{
			FProposed Item;
			if (!P->TryGetStringField(TEXT("field"), Item.Field) ||
				(!P->TryGetStringField(TEXT("label"), Item.Subject) &&
					!P->TryGetStringField(TEXT("collection"), Item.Subject)))
			{
				return Fail(Error, TEXT("scene.json: a Proposed item is incomplete"));
			}
			// A material has no label: its name says which. An item with a
			// name of its own is called by it.
			FString Entity;
			P->TryGetStringField(TEXT("entity"), Entity);
			if (const FMaterial* Named = Out.Materials.FindByPredicate(
					[&](const FMaterial& M) { return Item.Subject == TEXT("materials") && M.Id == Entity; }))
			{
				Item.Subject = Named->Name;
			}
			else if (const FElement* Owner = Out.Elements.FindByPredicate(
						 [&](const FElement& E) { return E.Id == Entity && !E.Name.IsEmpty(); }))
			{
				Item.Subject = Owner->Title();
			}
			if (Item.Subject == TEXT("site"))
			{
				Item.Subject = TEXT("Site");
			}
			// null for a value with no default.
			P->TryGetStringField(TEXT("proposed_display"), Item.Display);
			Out.Proposed.Add(MoveTemp(Item));
		}
		return ParseInteraction(*Root, Out, Error);
	}
}
